# T06 集成、归档与最终验收

**覆盖要求**：A1–A6。**依赖**：T01–T05 中实际选择和实施的轨道。

## 交付物

- 保持 `from_estree`、`Options`、Cargo 依赖和 README 调用示例的外部兼容；公开入口只做 orchestration，不泄漏 private module。
- 清理搬迁后的重复 helper、死分支和临时 seam；确认模块依赖方向没有循环泄漏。
- 更新架构计划、既有 from-estree 文档中受影响的链接和术语；不保留两份互相冲突的完整计划。
- 重新打包 Cargo crate，确认 test-only Node shim、临时 fixture 和架构 HTML 报告不进入发布归档。

## 设计链接与验收入口

- 以 [architecture](../design/architecture.md)、[decisions](../design/decisions.md)、既有 [contracts](../../from-estree/design/contracts.md) 和[总体验收](../acceptance.md)为准。
- 最终检查至少覆盖 Rust 1.97、稳定版 Rust、fmt、check、Clippy、doc、package 和 git diff check；Node 侧用同版 Oxc parser 的 JS/JSX/TS/TSX/d.ts 代表性对象验证。

## 集成验收

- 公开入口输入真实 Oxc Program、comments 和 sourceText 时，semantic/codegen/reparse 与拆分前基线一致。
- 无 source、hashbang duplicate comment、UTF-16/UTF-8、BigInt、RegExp、elision、CommonJS、TS directive、JSX roles 和对象编辑行为不回归。
- 结构错误和资源上限仍返回路径诊断；N-API 访问异常不被吞掉；arena 和 handle 生命周期没有跨 callback 泄漏。
- 归档只包含产品所需文件，单一公开入口仍可由独立消费者使用。

## 保留测试与临时验证

保留代表性 JS module 和 TSX happy paths；使用临时 harness 完成错误、边界、循环、性能和字段故障注入。若未来项目进入 stable 阶段，再按同一全项目测试预算为明确风险增加少量回归用例。

## 风险处置

- 行为差异：以拆分前 Node/Oxc 基线逐阶段比较，发现差异时回退最近一个 module 拆分。
- lifetime/arena 差异：禁止把 N-API handle 放进长期 AST 或异步任务；让编译器和同步 shim 同时验证。
- 过度拆分：使用 deletion test 和 interface-as-test-surface gate；不能证明 depth 的 module 不落地。
