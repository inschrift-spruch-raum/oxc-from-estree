# 当前架构事实与依赖图

## 已核实的 current module

当前只有 `src/lib.rs` 一个 Rust module，公开 interface 是 crate root 的 `from_estree`/`Options`。约 8.5k 行 implementation 将输入读取、资源/循环保护、source span、comment/trivia、语句/模块、表达式/字面量、JSX、TypeScript 与 AST 构造 helper 聚在一起。外部 seam 是有价值的；内部模块 locality 不足。

函数扫描确认约 170 个顶层转换函数。三个函数本身超过单文件限制：`read_statement_inner` 约 325 行、`read_class` 约 375 行、`read_ts_type_object` 约 553 行；因此迁移同时要收窄大 dispatch function，而不是只对源文件执行 move。`read_expression_object` 约 253 行，即使本身未超线，也不能与过多 helper 堆在同一文件。

## 当前职责簇和代码证据

| 职责簇 | 代表范围/函数 | 观察到的 friction |
| --- | --- | --- |
| Public facade/root | `from_estree` 119–235、Options 44–64 | 公开实现和大量 private helper 同住一个 module |
| Source / position / comments | `Positions`、`read_span` 262–462、`read_hashbang` 236–261、`read_comments`/trivia 7630–7936 | UTF-16、source slicing、comment 与 raw authority 泄漏给多个 reader |
| N-API input / traversal | `read_required_string` 66–80、Context 约 282–354、`cast_object` 6241 起及全文件 Object/Array access | ValueType、path、null/hole、预算和 cycle 的知识重复 |
| Program / statements / modules | `read_statement_inner` 659–983、modules 984–1942、后段 basic statements 8345–8510 | dispatch、声明、控制流、import/export 和 TS module 混合 |
| Class/function/bindings | class 2532–3060；functions/parameters/bindings 3529–4245 | 单个大 class dispatch 和跨语法递归互相穿透 |
| JSX | 1943–2531 | name role、attributes、nested element/fragment 共用 conversion state |
| TypeScript | 1402–1942、4246–5650、7997–8344 | type dispatcher 超长，type/member/module helper 分散 |
| Expressions/literals | 5651–7620、8034–8180 | expression dispatcher、assignment targets、operators、raw literals 和 templates 混在一起 |

## 目标内部依赖

目标文件职责与行数预算见[拓扑设计](topology.md)。概念依赖如下：

```text
lib.rs facade → convert/program
convert/program → statements, modules, expressions, JSX, TypeScript
statements → classes, functions, bindings, modules, expressions, TypeScript
expressions ↔ TypeScript/JSX recursive child conversion (private mutual seam)
all conversion families → input + source + context private capabilities
```

依赖边用于整体设计时定义 crate-private 可见性和互递归归属，不表示四个候选的优先级。一个 `ConversionContext` 是否保留、如何限制给子 module，属于 topology 一次性定稿的内部职责，不再由用户决定；禁止让每个 caller 构造多个重复 shallow context。

## 目标质量门

- **Deletion test**：删除任一目标 module，知识是否扩散到多个 caller？若不是，重新合并或重新界定，不能仅以“每文件短”作为结构质量。
- **Interface is the test surface**：保留测试从 crate root `from_estree` 进入；不得为内部 module 暴露新增 public Rust interface。
- **Two adapters**：当前只有 Node-API adapter；无用户明确新增 runtime 时，不增加 Rust fake、JSON 或 WASM adapter。
- **300 行**：每个 tracked/提交的产品代码文件按物理行数计数，含空行、注释和生成代码。优先 250 行以内，300 行硬停。长 match 通过按语义分族的 private handler 重构。
- **整体 cutover**：冻结完整 target topology 后再开展迁移；T03–T05 是同一迁移批次的协作切片，不形成可发布的部分架构。

## Cargo 发布注意

Cargo.toml 当前 `include` 白名单只有 `/README.md` 和 `/src/lib.rs`。目标多文件结构必须同步扩大白名单；最终检查构建源码与 `cargo package --list` 列表一致。当前未发现 GitHub workflow 或已跟踪 test/build script，因此计划要求运行可重复的临时完整 harness 和代码行数检查，但不假设已有 CI。
