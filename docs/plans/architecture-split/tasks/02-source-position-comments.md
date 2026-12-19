# T02 冻结完整目标拓扑与 private seam

**覆盖要求**：A2、A3、A4、A5、A6。**依赖**：T01；这是一次整体迁移前的设计任务，不是 source 模块的单独交付。

## 交付物

- 按 [topology](../design/topology.md) 完成所有目录、文件职责、可见性、互递归路径、Context capabilities、Cargo include 清单和每文件行预算的定稿。
- 明确 source/position/comment module 与 input、conversion、literal、JSX、TS 的 private seam；确认 comments/trivia 的 source authority 只在 source module 内解释。
- 把 `read_statement_inner`、`read_class`、`read_ts_type_object`、`read_expression_object` 的长 dispatch 重构目标写成 family handler 划分；不得原样落入单个文件。
- 明确所有外部 API 继续由 `src/lib.rs` facade 导出，内部 module 不新增 public API。

## 设计链接与实现边界

- [topology](../design/topology.md) 是本任务的文件职责和行数权威；[architecture](../design/architecture.md) 解释依赖方向；[decisions](../design/decisions.md) 冻结用户选择。
- 不在此任务发布或集成部分 source/input 拆分；T03–T05 必须使用同一冻结拓扑完成完整迁移。
- 若设计后发现某文件会超过 300 行，必须在迁移前继续分解；不能用压缩格式或生成文件规避。

## 局部验收

- 文件清单覆盖当前全部职责，无函数族无主；每个文件有 ≤300 行的保守预算（目标≤250）。
- API 不变清单包含 Rust public path、Node-API export、同步/错误行为和可观察 Oxc 结果。
- 用 deletion test 证明每个目标 module 收拢知识，而不是纯搬迁；没有新增假想 adapter。

## 风险

若先实现部分 module 再补拓扑，会导致 shared Context 和互递归 seam 反复改写；T02 完成前不得开始整体代码迁移。
