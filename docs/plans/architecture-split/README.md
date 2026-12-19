# Oxc ESTree 转换器架构拆分计划

> 状态：范围和硬约束已由用户确认；待执行。完整模块设计先完成，然后进行一次整体迁移。

## 目标与完成结果

把当前单文件 Oxc ESTree 反向转换器拆成一组有真实 seam 的 deep module，让 source/input、语句、表达式、JSX 和 TypeScript 的变化具有 locality 和 leverage；同时严格保持现有 Rust 与 Node-API 接口、调用行为和可观察的 Oxc 转换语义。迁移完成时，每一个提交到仓库的产品代码文件都不超过 300 个物理行。

最终完成标准：

- `from_estree`、`Options`、其他公开 Rust 类型/路径/可见性/参数和返回方式不变。
- Node-API 导出名、参数次序、同步行为和错误传播不变；AST 结构、semantic、codegen、reparse、位置和注释等可观察结果不变。
- 四个架构候选全部在同一 plan 和同一次整体迁移中完成；不设置候选优先级或部分交付阶段。技术依赖可以记录。
- 全部内部目录、module 责任和 private seam 在产品代码迁移前完整设计；设计完成后再进行统一迁移，不先发布逐块拆分的中间状态。
- 每个提交的产品代码文件 ≤300 物理行；包含 Rust 实现、提交的测试/测试支持、构建脚本和生成代码。优先以 250 行为目标。
- 现有完整验证矩阵全部通过；长期保留自动化测试仅为代表性 JS module 与 TSX happy path。
- Oxc-only 输入、无 JSON/Serde/整树镜像、arena 生命周期、scoped Node-API handle 和发布包内容约束继续成立。

## 已确认要求

| ID | 原始含义 | 负责任务 |
| --- | --- | --- |
| A1 | 只处理 Oxc 生成的 ESTree Object；不扩展为任意 ESTree 实现 | T01–T06 |
| A2 | Rust 与 Node-API 全部公开 API 保持不变 | T01、T02、T06 |
| A3 | 多 Rust 文件允许；实现可拆分，但所有模块同属一项完整交付 | T02–T05 |
| A4 | 先完成整个 target topology，再整体迁移；不按候选逐段发布 | T02–T06 |
| A5 | 每个提交的产品代码文件不超过 300 行 | T02–T06 |
| A6 | retained tests 限定为 JS/TSX happy path，但迁移后全量既有测试和验证全部过 | T01、T06 |
| A7 | 保持 source、span、comment、hashbang、directives、raw、字面量、JSX/TS 等现有语义 | T03–T06 |

## 硬约束和适用范围

- Rust 外部入口仍是 crate root 的同步 `from_estree`；`Options` 和所有已公开符号的完整可观察接口不改。
- Node-API addon 名称、形参顺序、同步调用方式和错误传播不改；不引入外部兼容 wrapper 来掩盖 Rust API 变化。
- 仅支持 Oxc `0.156.0` 默认 `parseSync(...).program`、同次解析的 `comments` 和可选 sourceText；不扩展 Acorn、Babel、任意 ESTree、JSON 转换或其他 runtime。
- 单文件限制已由用户针对本次架构拆分明确放宽；允许拆为多个 Rust 文件，但仍只暴露原有 API。
- 300 行按提交代码文件的物理行数验收，空行、注释、doc comment、格式化后的换行也计入。计划、README、Cargo manifest/lock 等非代码文件不计；生成代码、测试代码和脚本仍计。
- 当前只有一个已验证的 Node-API adapter；内部 helper/module 可重排，但不抽象假想的第二 runtime seam。

## 当前代码事实

- 最近主体提交 `7b88f06` 将约 8.5k 行转换实现加入单个 `src/lib.rs`；当前受版本控制的产品源码只有该文件。
- 当前 `src/lib.rs` 有约 170 个转换函数。`read_statement_inner` 约 325 行，`read_class` 约 375 行，`read_ts_type_object` 约 553 行；仅搬文件不能满足上限，必须按类别拆它们的 dispatch 和 handler。
- 当前 Cargo `include` 仅列出 `README.md` 与 `src/lib.rs`；迁移时必须扩展为包含所有新 Rust module，否则 crate 发布会漏文件。
- 当前仓库未发现 `.github` workflow、测试源码或构建脚本；项目现有 Node 验证 harness 位于临时宿主，需要 T01 保存/重建可重复的 out-of-tree 验证流程。
- 根目录没有 `GLOSSARY.md` 或 `docs/adr/`；继续引用既有 from-estree 计划 glossary/contracts，不创建空 glossary 或无必要 ADR。

## 交付路线与依赖

```text
T01 记录完整 API / 行为基线与可复现全量验证
  → T02 冻结全部目录、module 责任、private seam 和 ≤300 行文件拓扑
  → T03–T05 在同一迁移批次中完成 source/input、核心语法、TS/JSX 转换
  → T06 一次集成与 cutover：跑全量验证、检查所有文件行数、验证 Cargo 归档
```

T03–T05 是同一整体迁移的工作分区，不是优先级或可单独交付的阶段。模块间编译/调用依赖只约束 private seam 和合并顺序；不得在最终验证前发布只包含部分拆分的状态。

## 目标架构与导航

- 先读[设计索引](design/README.md)和[目标文件拓扑](design/topology.md)，再读[当前架构事实](design/architecture.md)与[已确认决策](design/decisions.md)。
- 执行包： [T01 基线](tasks/01-baseline-and-choice.md)、[T02 全量设计](tasks/02-source-position-comments.md)、[T03 source/input](tasks/03-input-validation.md)、[T04 语句与表达式](tasks/04-expression-literals.md)、[T05 TS/JSX](tasks/05-typescript-jsx.md)、[T06 集成验收](tasks/06-integration-and-acceptance.md)。
- 最终要求映射在[总体验收](acceptance.md)；语义细节仍以既有 [from-estree contracts](../from-estree/design/contracts.md) 和 [data mapping](../from-estree/design/data.md) 为权威。

## 测试阶段与保留预算

受影响代码按 unstable 处理。保留自动化测试只保留最高公开 seam 上的代表性 Oxc JS module 与 TSX happy paths，按全项目测试政策优先不超过 15%、硬上限 30%。这不缩小验证范围：完整旧 harness/临时复现、语义分析、codegen/reparse、边界/错误检查和 Rust 工具链/发布验证仍必须在整体迁移后全部通过。

## 设计决定状态

候选选择、文件拆分自由度、迁移策略、300 行口径、API 保持范围和测试要求都已由用户确认；没有等待用户决定的计划级事项。具体 internal helper 归属和小于 300 行的切分点由实现者按 [topology](design/topology.md) 与 deletion test 落实，不再作为用户决策。
