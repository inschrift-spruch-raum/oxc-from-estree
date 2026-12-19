# T01 基线与完整验证复现

**覆盖要求**：A1、A2、A5、A6、A8。**依赖**：无。

## 交付物

- 记录迁移前 crate-root Rust API、Node-API 导出/参数/同步行为、arena 和 Oxc 输入契约。
- 固定一个代表性 JS module 和一个 TSX happy path 的 semantic/codegen/reparse 基线，并保存可重复的临时 Node-API harness 入口；完整边界矩阵也要能在迁移后重放。
- 记录现有 170 个函数簇、超长 `read_statement_inner`/`read_class`/`read_ts_type_object` 的拆分约束和当前 Cargo package allowlist。
- 按测试政策确认 retained suite 只保留 JS/TSX happy path；完整 required verification 不因该预算而删除。

## 设计链接

- [current architecture](../design/architecture.md)、[topology](../design/topology.md)、[decisions](../design/decisions.md)、既有 [contracts](../../from-estree/design/contracts.md)。

## 局部验收

- 迁移前后可用同一输入重现 API、AST、semantic、codegen/reparse 和错误行为比较。
- 记录的命令和版本足以让 T06 重跑，而不是只保留口头结果。
- retained test-code ratio 和 300 行物理行数规则分别记录，不能混为一个预算。

## 风险

如果基线只覆盖成功路径，整体迁移后可能把 source/comment 或 error-path 变化误判为重构差异；用现有临时 harness 重放完整已验证矩阵。
