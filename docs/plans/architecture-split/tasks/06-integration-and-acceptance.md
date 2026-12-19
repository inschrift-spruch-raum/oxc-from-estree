# T06 一次整体集成、cutover 与最终验收

**覆盖要求**：A1–A8。**依赖**：T01–T05 全部完成；这是唯一允许把拆分结果集成/发布的任务。

## 交付物

- 在同一 migration/cutover 中合并 source/input、语句、类、模块、表达式、字面量、JSX 和 TypeScript 全部目标 module；不发布部分拆分状态。
- 保持 crate-root `from_estree`、`Options`、Node-API 调用、错误传播和 Oxc 语义完全兼容；清理重复 helper、死分支和临时 adapter。
- 更新 Cargo include 为全部新 Rust 源码，并用 package list/解包验证没有漏文件或纳入临时 harness。
- 运行代码文件物理行数 checker，确认每个产品/测试/生成/build 代码文件≤300行；运行 rustfmt 后再次检查。

## 设计链接

- [topology](../design/topology.md)、[decisions](../design/decisions.md)、[architecture](../design/architecture.md)、[acceptance](../acceptance.md)。
- 既有 [from-estree contracts](../../from-estree/design/contracts.md) 和 [data](../../from-estree/design/data.md) 继续约束外部和 AST 语义。

## 最终验收

- 完整 Node/Oxc 矩阵：JS、JSX、TS、TSX、d.ts、CommonJS，semantic、codegen、重解析、对象编辑、source omission、hashbang/comment、UTF-16/UTF-8、BigInt、RegExp、Infinity、elision、directive、import attributes/phase、JSX roles、TS declarations，以及错误/循环/预算/getter 异常。
- Rust 1.97.0 与已验证 stable 1.100.0 执行 offline locked check；fmt、Clippy、doc、package、package list 和 `git diff --check` 全通过。
- API diff 检查 crate-root public Rust interface、Node-API export/参数/同步方式/错误传播；无 JSON/Serde/拥有型 ESTree mirror。
- retained suite 仅包含代表性 JS module 与 TSX happy path；完整边界和错误验证以临时 harness/直接检查完成并移除超范围材料。

## 风险处置

- 任何行为差异以 T01 基线定位并回退整个未验收 cutover，不接受局部“近似通过”。
- 任何文件>300行、公开 API diff、Cargo 漏包、semantic/codegen/reparse 差异或 handle/arena 生命周期问题都阻止完成。
- Clippy warning 可记录但不能替代成功验收；当前基线的 pedantic/style warning 不得被误报为失败或成功。
