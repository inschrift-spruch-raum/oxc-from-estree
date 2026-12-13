# 调研笔记:Oxc 官方如何实现 Rust AST → ESTree

> Timeline: tree=tree-1f219d911c9d843e; tasks=research-note,binding,mapping

- 调研日期:2026-12-13(Asia/Shanghai)
- 证据基线:oxc-project/oxc 仓库 `main` 分支,commit `917013744cc3ae13bd65bccced8641e64122000e`(提交于 2026-12-13)
- 来源政策:仅第一方来源(官方 GitHub 源码、oxc.rs 官方文档、官方 npm 发布包在仓库内的源码);未使用任何第三方转述
- 引用格式:源码引用均锚定上述固定 commit,例如 [lib.rs#L371](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_parser/src/lib.rs#L371)
- 背景:本工作区项目 `oxc-from-estree` 是**反向**转换(ESTree → Oxc AST);本笔记回答官方的**正向**实现(Rust AST → ESTree)。本文件只是调研笔记,不修改任何源码

## TL;DR

1. **AST 定义是手写 Rust,ESTree 实现是离线生成的。** `crates/oxc_ast/src/ast/*.rs` 手写全部 AST 类型并打上 `#[estree(...)]` 标记属性;由 `tasks/ast_tools` 代码生成器读取标记,生成签入仓库的 [crates/oxc_ast/src/generated/derive_estree.rs](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_ast/src/generated/derive_estree.rs#L1-L2)(头部注明 Auto-generated code, DO NOT EDIT DIRECTLY!,并指明编辑入口是 `tasks/ast_tools/src/derives/estree.rs`)。这些标记在编译期是 no-op,只服务于代码生成。
2. **转换产物是 ESTree JSON 字符串,而不是逐节点构造 JS 对象。** 入口是 `Program::to_estree_json` / `to_pretty_estree_json` / `*_with_fixes`([serialize/mod.rs#L43-L76](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_ast/src/serialize/mod.rs#L43-L76)),底层是 `oxc_estree` crate 的手写高性能序列化器(直接往 `CodeBuffer` 写 JSON);JS 侧再 `JSON.parse`。
3. **Rust → JS 共三条边界通道:** ① npm 包 `oxc-parser` 的 N-API JSON 通道(默认);② raw transfer 零拷贝通道(仅 64 位小端;外部 `ArrayBuffer` + `#[repr(C)]` 稳定布局 + 生成的 JS 反序列化器,支持 eager / lazy / parent 变体);③ WASM(playground 与 oxc-parser 的 wasm32-wasi 构建;raw transfer 在 WASM32 上不可用,回落 JSON 通道)。
4. **节点/字段映射完全由属性驱动:** `rename`(BooleanLiteral/NullLiteral/NumericLiteral → ESTree `Literal`)、`add_fields`(补 Rust 结构没有的 `value`/`raw`)、`skip`、`prepend_to`(directives 并入 `body`)、`field_order`/`via`(Program 委托手写 `ProgramConverter`)、`from_span`、`json_safe`、`ts_type`、`raw_deser`(为 raw transfer 内嵌的 JS 反序列化片段)。
5. **位置与注释:** 每节点输出 `start`/`end`,`ranges=true` 时追加 `range:[start,end]`;Span 是 u32 UTF-8 字节偏移,在 N-API/JSON 输出前统一转成 UTF-16 偏移。`Program.comments` 在 JSON 中被 `#[estree(skip)]`——注释不在 ESTree JSON 里,而是作为独立数组以 NAPI 对象传输;raw transfer 通道由 JS 惰性 getter 提供。
6. **BigInt/RegExp 特殊处理:** JSON 表达不了这两类字面量,Rust 侧把 `value` 写成 `null` 并记录 fix path;JS 侧 `JSON.parse` 后按路径回填 `BigInt(...)`/`RegExp(...)`([wrap.js#L41-L64](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/napi/parser/src-js/wrap.js#L41-L64))。

## 1. Parser 入口(crates/oxc_parser)

| 事项 | 证据 |
|---|---|
| `Parser` 结构体与文档(Recursive Descent Parser for ECMAScript and TypeScript) | [lib.rs#L315-L324](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_parser/src/lib.rs#L315-L324) |
| `Parser::new(allocator, source_text, source_type)`;源文本**原位解析**,不复制进 arena | [lib.rs#L326-L339](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_parser/src/lib.rs#L326-L339) |
| 主入口 `Parser::parse(self) -> ParserReturn<'a>`(注释 Main entry point) | [lib.rs#L364-L377](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_parser/src/lib.rs#L364-L377) |
| 返回结构 `ParserReturn { program, module_record, diagnostics, ... }` | [lib.rs#L179-L230](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_parser/src/lib.rs#L179-L230) |
| 新式用法 `Source::from_str(...).parse()`(crate 级文档) | [lib.rs#L9-L17](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_parser/src/lib.rs#L9-L17) |
| 性能要点:AST 分配在内存 arena;`Span` 用 u32(上限 4 GiB) | [lib.rs#L25-L34](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_parser/src/lib.rs#L25-L34) |
| 官方文档:两阶段设计(parse → semantic)、arena/CompactString 优化 | [Parser Architecture](https://oxc.rs/docs/learn/architecture/parser.md)(oxc.rs 官方文档) |

parser 内部用专用 `ParserAstBuilder`([lib.rs#L105-L115](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_parser/src/lib.rs#L105-L115),实现在 `crates/oxc_parser/src/ast_builder.rs`)构造节点;`ParserReturn.program: Program<'a>` 即 Rust AST 根。此后**序列化与解析解耦**:ESTree 输出不经过 parser,而是独立的 `impl ESTree` 层。

## 2. AST 类型与 AstBuilder

### 2.1 AST 类型:手写定义 + 标记属性

`crates/oxc_ast/src/ast/{js,literal,jsx,ts,comment}.rs` 手写全部类型。文件头 [literal.rs#L3-L5](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_ast/src/ast/literal.rs#L3-L5) 明确:

> NB: `#[span]`, `#[scope(...)]`, `#[visit(...)]` and `#[generate_derive(...)]` do NOT do anything to the code. They are purely markers for codegen used in `tasks/ast_tools`.

- `BooleanLiteral` 定义([literal.rs#L18-L33](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_ast/src/ast/literal.rs#L18-L33)):`#[ast(visit)]` + `#[generate_derive(..., ESTree, ...)]` + `#[estree(rename = "Literal", add_fields(raw = BooleanLiteralRaw))]`
- crate 文档:AST types are similar to estree and typescript-eslint's definition([lib.rs#L7](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_ast/src/lib.rs#L7));`serialize` feature 启用 ESTree JSON 序列化([lib.rs#L24-L25](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_ast/src/lib.rs#L24-L25));`generated::derive_estree` 在该 feature 下编译([lib.rs#L64-L66](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_ast/src/lib.rs#L64-L66))
- 官方文档 [Parser Architecture](https://oxc.rs/docs/learn/architecture/parser.md) 的 AST Design Philosophy:Oxc 刻意拆开 estree 的歧义 `Identifier` 为 `BindingIdentifier` / `IdentifierReference` / `IdentifierName`,以贴近 ECMAScript 规范

### 2.2 `#[ast]` 过程宏:`#[repr(C)]` 是 raw transfer 的前提

[oxc_ast_macros/src/lib.rs#L14-L49](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_ast_macros/src/lib.rs#L14-L49):`#[ast]` 做两件事——(1) 给 `oxc_ast_tools` 标记该类型属于 AST;(2) 加 `#[repr(C)]`(struct)/`#[repr(u8)]`(无字段 enum)/`#[repr(C, u8)]`(有字段 enum)使内存布局可预测;再挂一个 no-op 的 `Ast` derive 以允许 helper 属性存在。`#[generate_derive(...)]` 对应的实现 generated ahead-of-time, rather than in a proc macro(L38-L41)。

### 2.3 AstBuilder:arena + NodeId 的薄壳

- [builder/mod.rs#L1-L16](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_ast/src/builder/mod.rs#L1-L16):节点构造方法定义在 AST 类型自身(如 `Statement::new_expression_statement(span, expr, &builder)`、`Vec::new_in(&builder)`);`AstBuilder` 提供内存 arena 与 `NodeId`
- [AstBuilder 结构(#L123-L148](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_ast/src/builder/mod.rs#L123-L148)):只持有一个 `&'a Allocator`;`node_id()` 返回 `NodeId::DUMMY`(真正的 NodeId 分配属 parser/semantic)
- 节点构造方法本体是**生成**的:[crates/oxc_ast/src/generated/ast_builder.rs](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_ast/src/generated/ast_builder.rs#L1-L2)(27270 行;生成器 `tasks/ast_tools/src/generators/ast_builder.rs`)

## 3. ESTree 序列化框架(crates/oxc_estree)

- trait `ESTree`:`fn serialize<S: Serializer>(&self, serializer: S)`([serialize/mod.rs#L29-L32](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_estree/src/serialize/mod.rs#L29-L32))
- trait `Serializer`([#L34-L71](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_estree/src/serialize/mod.rs#L34-L71)):`Formatter` / `StructSerializer` / `SequenceSerializer` 关联类型;`include_ts_fields()`(#L47-L48)、`ranges()`(#L50-L51)、`record_fix_path()`(#L59-L64,为 BigInt/RegExp 记 fix path)
- 具体 `ESTreeSerializer<Config, Formatter>`(#L85-L115);四个别名 #L73-L83:`CompactSerializer` / `PrettySerializer` / `CompactFixesSerializer` / `PrettyFixesSerializer`
- 输出 buffer 按 源码长度×16(紧凑)/×80(美化) 预分配,基于基准实测比例表([oxc_ast serialize/mod.rs#L26-L41](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_ast/src/serialize/mod.rs#L26-L41));`Program` 提供四个独立方法而非单方法带 flag,避免二进制膨胀(#L16-L24)
- `serialize_span`:恒输出 `start`/`end`,`ranges()` 时追加 `range`([structs.rs#L147-L158](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_estree/src/serialize/structs.rs#L147-L158))
- `serialize` feature 关闭时,[oxc_estree/src/lib.rs#L6-L10](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_estree/src/lib.rs#L6-L10) 提供占位空 trait,让 `#[generate_derive(ESTree)]` 标记照常存在

## 4. 节点/字段映射:属性驱动 + 离线生成 + 少量手写特化

### 4.1 生成器与产物

- 生成器:[tasks/ast_tools/src/derives/estree.rs#L1-L2](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/tasks/ast_tools/src/derives/estree.rs#L1-L2)(Derive for `ESTree` impls, which serialize AST to ESTree format in JSON);接受 `#[estree]` / `#[ts]` / `#[js_only]` 属性(#L37-L52)
- 产物:[generated/derive_estree.rs#L1-L2](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_ast/src/generated/derive_estree.rs#L1-L2)(3442 行)
- 生成样例(BooleanLiteral → ESTree `Literal`,[#L1989-L1998](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_ast/src/generated/derive_estree.rs#L1989-L1998)):

```rust
impl ESTree for BooleanLiteral {
    fn serialize<S: Serializer>(&self, serializer: S) {
        let mut state = serializer.serialize_struct();
        state.serialize_field("type", &JsonSafeString("Literal"));
        state.serialize_field("value", &self.value);
        state.serialize_field("raw", &crate::serialize::literal::BooleanLiteralRaw(self));
        state.serialize_span(self.span);
        state.end();
    }
}
```

`NullLiteral` 同样映射为 `Literal`(#L2000-L2009);`NumericLiteral` 的 `raw` 直接取自 Rust 字段(#L2011-L2019)。

### 4.2 `#[estree(...)]` 属性词表(实测样例)

| 属性 | 作用 | 样例 |
|---|---|---|
| `rename` | 改 ESTree type / variant 名 | [literal.rs#L25,L42,L57](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_ast/src/ast/literal.rs#L25-L57) 三个 Literal 统一;[comment.rs#L15-L31](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_ast/src/ast/comment.rs#L15-L31) SingleLineBlock/MultiLineBlock→Block,HtmlOpen/HtmlClose→Line |
| `add_fields` | 输出中追加 Rust 结构没有的字段 | [literal.rs#L25,L42](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_ast/src/ast/literal.rs#L42)(raw;value = Null + raw) |
| `skip` | 不输出该字段 | [js.rs#L59-L65](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_ast/src/ast/js.rs#L59-L65)(source_text、comments) |
| `field_order` / `via` / `prepend_to` | 字段重排 / 委托手写转换器 / 合并进前序字段 | [js.rs#L54,L67-L68](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_ast/src/ast/js.rs#L54-L68)(Program via = ProgramConverter;directives prepend_to = body) |
| `from_span` / `json_safe` | 从 span 派生字段;JSON 安全字符串包装 | [literal.rs#L68-L70](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_ast/src/ast/literal.rs#L68-L70)(NumericLiteral.raw) |
| `no_rename_variants` / `no_ts_def` | 变体保持原名;不出现在 TS 定义 | [comment.rs#L15](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_ast/src/ast/comment.rs#L15) |
| `ts_type` | 该字段在生成的 TS 类型中的类型 | [serialize/literal.rs#L13-L16](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_ast/src/serialize/literal.rs#L13-L16) 等 |
| `raw_deser` / `raw_deser_inline` | 内嵌 JS 代码,供 raw transfer 生成的 JS 反序列化器逐字段读取 | [serialize/mod.rs#L83-L100](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_ast/src/serialize/mod.rs#L83-L100);[serialize/literal.rs#L15,L39,L64-L67](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_ast/src/serialize/literal.rs#L64-L67) |

### 4.3 手写特化(crates/oxc_ast/src/serialize/)

少数类型走 生成骨架 + 手写转换器 的混合模式:

- `ProgramConverter`([serialize/mod.rs#L122-L135](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_ast/src/serialize/mod.rs#L122-L135)):手写 `impl ESTree` 输出 `type: "Program"`、`body = Concat2(directives, body)`(directives 按 estree 惯例并入 body)、`sourceType`、`hashbang`、`span`;Program 的 `#[estree(via = ProgramConverter)]` 让生成的 impl 直接委托它([generated/derive_estree.rs#L16-L20](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_ast/src/generated/derive_estree.rs#L16-L20))
- 字面量 `raw` 字段([serialize/literal.rs](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_ast/src/serialize/literal.rs#L8-L50)):`BooleanLiteralRaw` 输出 true/false 或 null(#L8-L31);`NullLiteralRaw`(#L33-L50);`BigIntLiteralValue` 输出 null 并 `record_fix_path()`(#L52-L78),`bigint` 字段来自 Rust 的 `value`(#L80-L90)
- 其余手写文件:basic.rs(Null / EmptyArray)、js.rs、jsx.rs、ts.rs

## 5. 位置映射

- Rust 侧 `Span { start, end }` 是 **u32 UTF-8 字节偏移**(官方文档 [parser.md](https://oxc.rs/docs/learn/architecture/parser.md) Performance 节:Span offsets uses u32)
- JSON 输出:每节点 `start`、`end`;`ranges=true` 时追加 `range: [start, end]`([structs.rs#L147-L158](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_estree/src/serialize/structs.rs#L147-L158);开关来自 N-API `ParserOptions.range`,[napi lib.rs#L179](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/napi/parser/src/lib.rs#L179))
- **UTF-8 → UTF-16**:JS 生态的偏移惯例是 UTF-16。N-API JSON 通道在序列化**前**调 `convert_utf8_to_utf16` 改写 program / module_record / errors 中的 span([napi lib.rs#L196-L198](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/napi/parser/src/lib.rs#L196-L198),随后才 `to_estree_json_with_fixes` #L218);raw transfer 用 `Utf8ToUtf16` 访问器([raw_transfer.rs#L8](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/napi/parser/src/raw_transfer.rs#L8));tokens 两种实现也都做 UTF-8→UTF-16([oxc_estree_tokens/src/lib.rs#L12](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_estree_tokens/src/lib.rs#L12))

## 6. 注释映射

- `Program.comments` 标注 `#[estree(skip)]`([js.rs#L62-L65](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_ast/src/ast/js.rs#L62-L65))→ **ESTree JSON 的 Program 节点不含 comments**
- N-API 通道:注释转为 napi 对象数组 `Comment { type: 'Line'|'Block', value, start, end }` 单独返回([oxc_napi/src/comment.rs#L3-L11](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_napi/src/comment.rs#L3-L11);组装见 [napi lib.rs#L196-L222](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/napi/parser/src/lib.rs#L196-L222));JS 类型同构([index.d.ts#L26-L31](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/napi/parser/src-js/index.d.ts#L26-L31))
- hashbang:JS 文件时被插入为首条 `Line` 注释(TS 不插;注释里给出 typescript-eslint#6500 的理由,[napi lib.rs#L199-L215](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/napi/parser/src/lib.rs#L199-L215))
- `CommentKind` → estree 名映射:SingleLineBlock/MultiLineBlock→Block,HtmlOpen/HtmlClose→Line([comment.rs#L15-L31](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_ast/src/ast/comment.rs#L15-L31))
- 为什么不进 JSON:官方注释——comments often contain characters which need escaping in JSON, which is slow, so it's probably faster to transfer comments as NAPI types (which we do)([serialize/mod.rs#L137-L143](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_ast/src/serialize/mod.rs#L137-L143));raw transfer 中 `CommentValue` 用 `raw_deser` 直接 `SOURCE_TEXT.slice(...)` 取原文(#L144-L154);Program 的 raw_deser JS 里还有 `IF LINTER` 条件下的惰性 `get comments()`(#L92-L99)

## 7. Rust → JS 边界(三条通道)

### 7.1 N-API JSON 通道(默认;npm 包 oxc-parser)

Rust 侧([napi/parser/src/lib.rs](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/napi/parser/src/lib.rs#L125-L223)):

1. `#[napi] parse` → `AsyncTask<ParseTask>`(#L125-L132);`parse_sync` 同步(#L148-L156)
2. `parse_with_return`(#L170-L223):解析 →(可选)semantic 错误 → `convert_utf8_to_utf16` → comments 数组(+hashbang)→ `program.to_estree_json_with_fixes(include_ts_fields, ranges)`(#L217-L218)→ module record 经**手写** `EcmaScriptModule::from`([convert.rs#L11-L76](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/napi/parser/src/convert.rs#L11-L76))→ `ParseResult { program_and_fixes, module, comments, errors }`(#L222)
3. `include_ts_fields`:TS 文件为 true(#L57-L60, #L217),输出 TS 附加字段

JS 侧([napi/parser/src-js/](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/napi/parser/src-js/index.js#L60-L103)):

- 分发器 `parseSync` / `parse` 按 options 选择 raw / lazy / 默认(#L60-L70, #L93-L103)
- 默认路径 [wrap.js#L1-L28](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/napi/parser/src-js/wrap.js#L1-L28):`result.program` 是 JSON 字符串,getter 里惰性 `jsonParseAst` → `JSON.parse` 得 `{ node, fixes }`,再按 fix 路径回填 `BigInt(...)` / `RegExp(...)`(#L41-L64)
- TS 声明 [index.d.ts#L1](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/napi/parser/src-js/index.d.ts#L1)(NAPI-RS 自动生成):`ParseResult.program` 类型为 `@oxc-project/types` 的 `Program`(#L4-L7, #L59-L64)

### 7.2 Raw Transfer 零拷贝通道(可选 rawTransfer 选项)

- 仅 64 位小端可用,WASM32 明确排除([napi lib.rs#L22-L30](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/napi/parser/src/lib.rs#L22-L30))
- Rust:[createBuffer](crates/oxc_napi/src/raw_transfer.rs#L397-L421) 分配定长 arena 块并包装成**外部 ArrayBuffer**(所有权移交 JS finalizer);JS 把源码写进 buffer 后调 `parseRaw` / `parseRawSync`,Rust 解析**直接写入同一 buffer**(AST 从 buffer 尾部向前写,末尾记录 `Program` 偏移,[napi/parser/src/raw_transfer.rs#L167-L260](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/napi/parser/src/raw_transfer.rs#L167-L260) → `raw_transfer::parse_into_buffer`)
- `#[repr(C)]` 稳定布局(§2.2)使 JS 能按偏移直接读内存
- JS 侧反序列化器是**生成的**:[napi/parser/src-js/generated/deserialize/](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/napi/parser/src-js/generated/deserialize/js.js#L1-L2) 的 `{js,ts}[_range][_parent].js`,头部指明生成器 `tasks/ast_tools/src/generators/raw_transfer.rs`;上层封装 [src-js/raw-transfer/](https://github.com/oxc-project/oxc/tree/917013744cc3ae13bd65bccced8641e64122000e/napi/parser/src-js/raw-transfer) 的 eager.js / lazy.js 提供 eager 与 experimentalLazy 两种消费方式;`*_parent` 变体在构建 ESTree 对象的同时维护 `parent` 指针(生成文件头 L4-L11 的 `parent` 变量)
- 逐字段的 JS 读取逻辑来自 Rust 属性中的 `raw_deser` 片段(§4.2)——即**同一份声明同时驱动 Rust JSON 序列化器与 JS raw 反序列化器**
- tokens:raw 模式用 `oxc_estree_tokens::update_tokens` 原地改写 token Kind,JSON 模式用 `to_estree_tokens_json`([oxc_estree_tokens/src/lib.rs#L1-L26](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_estree_tokens/src/lib.rs#L1-L26))

### 7.3 WASM 通道

- playground:[napi/playground/src/lib.rs#L49-L67](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/napi/playground/src/lib.rs#L49-L67) 定义 `#[napi] class Oxc`;`run()` 解析后 `self.ast_json = program.to_pretty_estree_json_with_fixes(include_ts_fields, false)`(#L398-L400),comments 走 `get_comments()`(#L81-L84)——与 Node 通道复用同一套 ESTree JSON 代码
- npm oxc-parser 自身也发布 wasm32-wasi 构建(src-js 下 parser.wasi*.cjs/js、wasm.js;[index.d.ts#L18-L24](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/napi/parser/src-js/index.d.ts#L18-L24) 的 `__napiBindingTarget` 含 wasm32-wasi / wasm32-wasip1);因 raw transfer 不支持 WASM(§7.2 第一条),WASM 上一律走 JSON 通道

## 8. 手写 vs 生成代码清单

| 类别 | 文件 | 说明 |
|---|---|---|
| 手写 | crates/oxc_ast/src/ast/*.rs | AST 定义 + `#[estree]` 标记 |
| 手写 | crates/oxc_estree/src/** | ESTree trait + 序列化框架(紧凑/美化/fixes) |
| 手写 | crates/oxc_ast/src/serialize/*.rs | Program / 字面量 / 注释等特化转换器 |
| 手写 | crates/oxc_ast/src/builder/mod.rs | AstBuilder 薄壳(arena + NodeId) |
| 手写 | crates/oxc_parser/** | 解析器 + ParserAstBuilder |
| 手写 | napi/parser/src/convert.rs | ModuleRecord → EcmaScriptModule |
| 手写 | napi/parser/src-js/*.js(非 generated) | 分发器、wrap.js、raw-transfer 封装 |
| 生成 | [crates/oxc_ast/src/generated/derive_estree.rs](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_ast/src/generated/derive_estree.rs#L1-L2) | ← tasks/ast_tools/src/derives/estree.rs |
| 生成 | [crates/oxc_ast/src/generated/ast_builder.rs](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_ast/src/generated/ast_builder.rs#L1-L2)(27270 行) | ← tasks/ast_tools/src/generators/ast_builder.rs |
| 生成 | [napi/parser/src-js/generated/**](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/napi/parser/src-js/generated/deserialize/js.js#L1-L2)(deserialize/lazy/visit/constants) | ← tasks/ast_tools/src/generators/raw_transfer.rs |
| 生成 | [npm/oxc-types/types.d.ts](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/npm/oxc-types/types.d.ts#L1-L2)(1937 行) | ← tasks/ast_tools/src/generators/typescript.rs |
| 生成 | [napi/parser/src-js/index.d.ts](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/napi/parser/src-js/index.d.ts#L1) | ← NAPI-RS 代码生成 |
| 生成(未用) | napi/parser/src/generated/derive_estree.rs | 模板产物;[lib.rs#L32-L36](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/napi/parser/src/lib.rs#L32-L36) 注明 intentionally not import |
| 编译期宏 | crates/oxc_ast_macros | `#[ast]` = repr(C) + 标记;`Ast` derive 是 no-op,无代码生成 |

## 9. 官方发布物

- npm 包名 `oxc-parser`(napi/parser/package.json 的 name 字段)
- ESTree 兼容 TS 类型发布为 `@oxc-project/types`(npm/oxc-types/package.json;[types.d.ts#L1-L10](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/npm/oxc-types/types.d.ts#L1-L10) 头部注明生成器,`Program` 接口含 `parent?: null`,与 raw transfer 的 parent 变体呼应)
- `visitorKeys` 与 `Visitor` 类随包导出([index.d.ts#L11-L16](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/napi/parser/src-js/index.d.ts#L11-L16)),供遍历/检查工具使用

## 10. 对本项目(ESTree → Oxc AST)的启示

1. 官方把 AST↔外部格式 做成 声明式属性 + 离线生成;反向转换若要长期维护,同样建议 schema/属性驱动地生成转换代码,而非手写全量 match。
2. 需要显式处理的非平凡映射(官方正向已定义):Literal 系合并(Bool/Null/Numeric→`Literal` + raw 派生)、directives 并入 body、TS 附加字段开关、可选 `range` 字段、UTF-16↔UTF-8 偏移换算、BigInt/RegExp 的 value 修复、comments 独立于 Program 传输。
3. 官方 JSON 不含 `parent`(raw transfer 的 parent 是 JS 侧生成物);反向构建 Oxc AST 时 span 采用 u32 字节偏移,需自行做 UTF-16→UTF-8 换算。
4. 本次浏览的 `crates/` 与 `tasks/` 目录清单中未见官方 ESTree→Oxc AST 反解析 crate(基于目录级浏览,未做全库代码搜索,见 §11)。

## 11. 不确定项 / 未尽事项

- oxc.rs 的 `docs/learn/concepts/ast` 页面多次抓取失败(fetch 服务端错误),本笔记仅成功抓取 [architecture/parser.md](https://oxc.rs/docs/learn/architecture/parser.md);estree 专页(若存在)未取证。文档站源码仓库(疑似 oxc-project/oxc-project.github.io)的 API 请求同样不稳定,未核对到文档源文件路径。
- `include_ts_fields=true` 时具体附加哪些 TS 字段未逐一列举(机制见 [structs.rs#L38](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/crates/oxc_estree/src/serialize/structs.rs#L38) `serialize_ts_field` 与 [napi lib.rs#L57-L60,L217](https://github.com/oxc-project/oxc/blob/917013744cc3ae13bd65bccced8641e64122000e/napi/parser/src/lib.rs#L217))。
- generated/derive_estree.rs 中 enum(Expression 等)的分发细节未引用,只引用了 struct impl 样例。
- raw transfer 的 lazy/parent 变体只核对了文件头与头部逻辑,未逐行核对全部 6000+ 行生成物。
- 未下载 npm 发布 tarball 逐字节比对;以仓库内源码 + npm 名称/版本为代理证据(registry 存在 oxc-parser@0.152.0)。
- §10.4 的 官方无反向转换器 结论基于目录清单浏览,非全仓库代码搜索。

## 12. 关键证据文件一览

| # | 文件(锚定 commit 9170137) | 关键行 |
|---|---|---|
| 1 | crates/oxc_parser/src/lib.rs | L179-L230(ParserReturn);L315-L339(Parser/new);L364-L377(parse) |
| 2 | crates/oxc_ast/src/lib.rs | L7(estree 相似);L24-L25(serialize feature);L56-L66(generated 模块) |
| 3 | crates/oxc_ast/src/ast/literal.rs | L3-L5(标记=codegen);L18-L71(#[estree] 样例) |
| 4 | crates/oxc_ast/src/ast/js.rs | L44-L71(Program;comments skip;directives prepend_to;via) |
| 5 | crates/oxc_ast/src/ast/comment.rs | L11-L32(CommentKind→Line/Block) |
| 6 | crates/oxc_ast/src/builder/mod.rs | L1-L16(文档);L123-L165(AstBuilder) |
| 7 | crates/oxc_ast_macros/src/lib.rs | L14-L49(#[ast] = repr(C) + 标记) |
| 8 | crates/oxc_estree/src/lib.rs | L6-L10(占位 trait) |
| 9 | crates/oxc_estree/src/serialize/mod.rs | L29-L115(ESTree/Serializer/ESTreeSerializer) |
| 10 | crates/oxc_estree/src/serialize/structs.rs | L147-L158(serialize_span: start/end/range) |
| 11 | crates/oxc_ast/src/serialize/mod.rs | L16-L77(to_estree_json 等);L83-L161(ProgramConverter、CommentValue) |
| 12 | crates/oxc_ast/src/serialize/literal.rs | L8-L90(BooleanLiteralRaw/BigInt fixes) |
| 13 | crates/oxc_ast/src/generated/derive_estree.rs | L1-L2(生成头);L16-L20;L1989-L2019 |
| 14 | crates/oxc_ast/src/generated/ast_builder.rs | L1-L2(生成头;27270 行) |
| 15 | tasks/ast_tools/src/derives/estree.rs | L1-L60(生成器) |
| 16 | napi/parser/src/lib.rs | L22-L36(raw transfer 限制);L125-L223(parse/parseSync/ParseResult) |
| 17 | napi/parser/src/convert.rs | L11-L76(module record 手写转换) |
| 18 | crates/oxc_napi/src/comment.rs | L3-L11(napi Comment) |
| 19 | crates/oxc_napi/src/raw_transfer.rs | L397-L421(外部 ArrayBuffer) |
| 20 | napi/parser/src/raw_transfer.rs | L26-L54;L149-L260(parseRaw 写入 buffer) |
| 21 | napi/parser/src-js/index.js + wrap.js | index.js L60-L103(分发);wrap.js L1-L64(JSON.parse + fixes) |
| 22 | napi/parser/src-js/generated/deserialize/*.js | L1-L2(生成器 raw_transfer.rs) |
| 23 | napi/playground/src/lib.rs | L49-L67;L398-L400(WASM ast_json) |
| 24 | npm/oxc-types/types.d.ts | L1-L10(生成 TS 类型;Program) |
| 25 | oxc.rs 官方文档 | [docs/learn/architecture/parser.md](https://oxc.rs/docs/learn/architecture/parser.md) |
