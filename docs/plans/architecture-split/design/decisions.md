# 已确认决策与实施责任

以下决策由用户在 grilling 中确认；这些是本计划的硬约束，不是待回答问题。

## D1：四个候选是一个完整范围，不设先后优先级

source/position/comments、N-API input/validation、expression/literal、TypeScript/JSX 全部进入同一个完整 plan 和一次整体迁移。可以说明真实编译/递归依赖，但不得把某一候选列为先行交付或要求用户选一个。

## D2：内部多文件，外部 API 完全不变

Rust 公共 interface（`from_estree`、`Options`、公开类型路径、参数、返回值、可见性）、Node-API 导出名/形参顺序/同步语义/错误传播，以及输出 Oxc AST、semantic、codegen/reparse、span/comment 的可观察结果全部保持。允许新增 private Rust modules；原有单文件硬约束已由此计划明确放宽。

## D3：完整设计冻结后一次整体迁移

迁移开始前完成全目标目录、文件职责、递归/Context seam、每文件行预算、Cargo include 清单和测试入口设计。随后以同一 migration/cutover 完成全部模块；可按职责并行实现和检查，但不能把部分拆分作为独立交付或把其他候选延期。

## D4：每个提交的产品代码文件最多 300 行

包含产品 Rust 源码、提交的测试/测试辅助代码、build scripts 和生成源码。采用物理行数口径（空行与注释计入），300 为硬上限、250 为推荐目标。README、计划 Markdown、Cargo.toml/Cargo.lock 等非代码文件不计。行数检查本身若提交，也属于代码文件并受同一限制。

## D5：测试保留范围小，验收覆盖完整

长期保留的自动化测试只保留代表性 Oxc JS module 和 TSX happy paths。整体迁移后仍须运行当前完整 JS/JSX/TS/TSX/d.ts/CommonJS、semantic/codegen/reparse、boundary/error harness 和 Rust fmt/check/clippy/doc/package/stable 检查。不能以 unstable test policy 缩减 required behavior 的验证。

## D6：内部拓扑由实施者负责

用户不指定文件拓扑。实施者按 [topology](topology.md) 的目标职责、deletion test、递归依赖和 300 行限额选择 private helper 落点；无需把命名、Context 分片和每个函数分派再次交给用户。若实际实现暴露当前设计中无法满足的 API/行数/测试要求，应在实现前报告具体冲突，不默默变更约束。

## 未决事项

没有计划级用户决策待确认。具体内部 helper 归属是实现细节，由 T02/T03–T05 按已确认目标和验收门槛完成。
