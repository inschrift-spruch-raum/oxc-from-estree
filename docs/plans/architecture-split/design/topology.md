# 目标文件拓扑与行数预算

## 冻结目标

把所有当前转换责任纳入同一次内部迁移。目录在迁移前一次性设计完整，代码不得分阶段发布为“只拆 source”或“只拆 expression”的中间实现。以下是按已有 170 个函数簇归纳的目标文件清单；每个具体文件在实现时可因真实依赖合并或再细分，但不能改变外部 API、遗漏职责或突破行数硬限。

## 外部 facade 与共享状态

| 文件 | 责任 | 约束 |
| --- | --- | --- |
| `src/lib.rs` | 保留现有 `from_estree` 与根级 re-export，公开路径、参数、可见性和同步行为不变 | 只做 facade/root orchestration；目标不超过 150 行 |
| `src/options.rs` | `Options`、默认值和文档 | root re-export 保持原路径；≤200 行 |
| `src/context.rs` | arena builder、深度/节点预算、active-cycle、共享 private conversion state | 只放真正共享状态；不把整个 Context API 暴露给调用方；≤250 行 |

## 输入与 source

| 文件 | 责任 | 当前函数簇 |
| --- | --- | --- |
| `src/input/mod.rs` | input 内部 facade | object/array/traversal reader |
| `src/input/object.rs` | required/optional、对象 cast、字段类型及路径错误 | `read_required_string`、`cast_object` 和对象字段读取公共规则 |
| `src/input/array.rs` | 必需/可选数组、长度上限、null/hole 判定 | 数组迭代及稀疏元素检查 |
| `src/input/traversal.rs` | 递归 enter/leave、cycle 与资源预算 | `Context::enter` 等遍历防护 |
| `src/source/mod.rs` | source 内部 facade | position/comments/trivia |
| `src/source/positions.rs` | UTF-16 offset、range/start/end 一致性、UTF-8 span 与 source slice | `Positions`、`read_span`、`read_utf16_offsets`、`byte_span`、`checked_offset` |
| `src/source/comments.rs` | Oxc comments、hashbang comment 读取和顺序/去重 | `read_hashbang`、`read_comments`、comment classification |
| `src/source/trivia.rs` | 注释 attachment、trailing trivia 和 source trivia 语义 | `attach_trailing_trivia`、`matches_infix_gap` 等 |

## Program 与语句族

| 文件 | 责任 | 当前函数簇 |
| --- | --- | --- |
| `src/convert/mod.rs` | 统一 private 转换入口与必要的互递归 glue | 不复制 N-API/source 规则 |
| `src/convert/program.rs` | Program 根、sourceType、hashbang/comments、directives 与 body 装配 | `from_estree` 下沉的非公开根编排、`read_directives_and_statements` |
| `src/convert/statements/mod.rs` | 语句分派和局部 facade | `read_statement`、小型 dispatch |
| `src/convert/statements/basic.rs` | empty/debugger/expression/return/throw/break/continue/labeled/with | basic leaf statement readers |
| `src/convert/statements/control.rs` | if/switch/try/catch/while/do-while | control statement readers |
| `src/convert/statements/loops.rs` | for/for-in/for-of 与 init/left 字段角色 | loop statement readers |
| `src/convert/statements/declarations.rs` | variable declaration/declarator 和 statement/declaration 转换 | variable declaration readers |
| `src/convert/statements/functions.rs` | function declaration/expression/arrow body 装配 | function readers |
| `src/convert/statements/parameters.rs` | formal parameters、parameter item/rest 和 TS this parameter interop | parameter readers |
| `src/convert/statements/bindings.rs` | binding identifier、pattern、object/array/rest/default | binding-pattern readers |
| `src/convert/classes/mod.rs` | class facade 和类定义 dispatch | `read_class` 的 orchestration |
| `src/convert/classes/definition.rs` | class declaration/expression、heritage、decorators、accessibility | class root readers |
| `src/convert/classes/members.rs` | method/property/static block/member element 与 member key | class member 分派与 key readers |
| `src/convert/modules/mod.rs` | import/export 内部 facade | 不接触公开 Node-API facade |
| `src/convert/modules/attributes.rs` | import/export attributes、with/assert keyword 与 trivia | module attributes reader |
| `src/convert/modules/imports.rs` | import declaration/specifier/phase/source | import readers |
| `src/convert/modules/exports.rs` | export named/default/all、export specifier 和 module export name | export readers |

## Expressions、literal、JSX 与 TypeScript

| 文件 | 责任 | 当前函数簇 |
| --- | --- | --- |
| `src/convert/expressions/mod.rs` | expression 内部 facade 与递归入口 | expression conversion internal seam |
| `src/convert/expressions/dispatch.rs` | expression type dispatch，分派到 family handler | 当前 `read_expression_object`；须拆长 match arms |
| `src/convert/expressions/operators.rs` | unary/binary/logical/update/conditional/await/yield/sequence | operator readers 与 operator enums |
| `src/convert/expressions/targets.rs` | assignment target、array/object assignment patterns 与 member target | assignment target readers |
| `src/convert/expressions/collections.rs` | array/object、property、spread、member access | arrays/objects/property/member readers |
| `src/convert/expressions/calls.rs` | call/new/import/meta property/arguments | call/new/import expression readers |
| `src/convert/expressions/templates.rs` | template element/literal、tagged template、parenthesized expression | template readers |
| `src/convert/literals/mod.rs` | literal dispatch/internal facade | Oxc literal conversion |
| `src/convert/literals/strings.rs` | string raw spelling、string literal、JSX text raw | string readers and spelling checks |
| `src/convert/literals/numbers.rs` | numeric raw spelling、NumberBase/Infinity/radix helpers | numeric readers and parsing helpers |
| `src/convert/literals/bigint.rs` | decimal BigInt and radix spelling | BigInt readers and canonicalization |
| `src/convert/literals/regexp.rs` | regex pattern/flags/raw span handling | RegExp readers and flag helpers |
| `src/convert/jsx/mod.rs` | JSX node dispatch/private facade | JSX conversion entry |
| `src/convert/jsx/names.rs` | JSX identifier/member/name role restoration | JSX name readers |
| `src/convert/jsx/attributes.rs` | JSX attribute/name/value/spread and nested expression | JSX attribute readers |
| `src/convert/jsx/elements.rs` | JSX element/fragment opening/closing/children | element/fragment readers and child conversion |
| `src/convert/typescript/mod.rs` | TS internal facade and type/declaration dispatch | TS conversion entry |
| `src/convert/typescript/names.rs` | TS type/name/query/import qualifier/name helpers | TS name readers |
| `src/convert/typescript/types/mod.rs` | type dispatch and internal recursive seam | `read_ts_type_object` orchestration |
| `src/convert/typescript/types/atomic.rs` | primitive/literal/reference/operator/array/indexed/infer/parenthesized types | leaf and atomic type readers |
| `src/convert/typescript/types/composite.rs` | union/intersection/conditional/mapped/tuple/function/composite type branches | composite type handlers |
| `src/convert/typescript/types/members.rs` | type members, signatures, type parameters/arguments and interface body | TS member/signature readers |
| `src/convert/typescript/declarations.rs` | interface/type alias/enum/member and implements/heritage | TS declaration readers |
| `src/convert/typescript/modules.rs` | TS module reference/declaration/namespace/module block/instantiation | TS module readers |

AST builder construction stays beside its syntax-family conversion; do not add a generated mega-file solely to relocate helper calls. If implementation evidence reveals a distinct builder module with a small interface and real depth, it may be introduced only if every code file remains within the hard limit and API compatibility is preserved.

## 300 行硬限制与处理超长函数

- 每个提交到仓库的产品代码文件最多 300 个物理行；空行、注释、doc comment 和 rustfmt 后换行都计入。该限制包含 Rust 实现、提交的测试/测试辅助代码、build scripts、生成代码和行数检查脚本；README、计划文档、Cargo.lock、Cargo.toml 等非代码文件不计入。
- 目标软上限为 250 行，为 rustfmt、文档和必要错误处理留余量。若整理/格式化后为 251–300 行仍合格；301 行即不合格。不能删除必要注释、压缩格式或把生成代码藏到另一个超限文件来规避。
- 在当前实现中 `read_statement_inner` 约 325 行、`read_class` 约 375 行、`read_ts_type_object` 约 553 行；整体迁移必须把它们重构为类别 dispatch + 有明确语义的 private family handlers，不能原样搬入单个新文件。`read_expression_object` 约 253 行，单独已有近上限，需与其他大 helper 分离。
- file list 是按真实代码责任规划，不是一函数一文件。若任何目标文件超过 250 行，先检查能否按封闭的语法族进一步分解；超过 300 行必须拆分后才能验收。
- 测试政策的 test-code ratio 仍按有效源代码行统计并排除空行/注释；它与物理文件行数是两个独立约束。保留测试只含代表性 JS/TSX happy path，但所有现有完整验证仍须运行。

## 依赖和可见性

```text
lib.rs facade
  └── convert/program
       ├── statements ── classes / functions / bindings / modules
       ├── expressions ── literals
       ├── JSX ── expressions
       └── TypeScript ── expressions / statements
input + source + context are shared private implementation seams
```

此图表达技术调用/类型依赖，不表示候选优先级或可分阶段交付。完整目标拓扑和所有 private seam 必须先定稿；之后所有模块作为同一迁移批次实现，最终只在全量验收通过后集成/发布。

## Cargo 发布约束

当前 Cargo manifest 的 `include` 只列出 `/README.md` 和 `/src/lib.rs`。多文件迁移时必须把 Cargo package allowlist 更新为覆盖全部 `src/**/*.rs`，并由 `cargo package --list` 和 `cargo package` 验证每个 module 都进入 crate；不扩大到临时 harness、target 或其他无关文件。
