# T05 TypeScript / JSX 迁移切片

**覆盖要求**：A1、A2、A5、A6。**依赖**：T01、T02、T03、T04；属于同一整体迁移批次，不能单独交付。

## 交付物

- 按 [topology](../design/topology.md) 收拢 JSX names/attributes/elements 和 TS names/types/members/declarations/modules。
- 保持 JSX intrinsic/reference/this role、nested JSX、TS/TSX/d.ts、ambient/global/module/type/signature/declaration 和 expression interop。
- 重构 `read_ts_type_object` 的超长 dispatcher 为 atomic/composite/member 等 family handlers；每个文件≤300 行。
- 让父级 dispatch 只知道语言族转换责任，不暴露 Node-API/source/arena implementation 细节。

## 设计链接与边界

- [topology](../design/topology.md) 的 JSX/TypeScript 文件是目标责任；既有 [W7](../../from-estree/tasks/07-extensions.md) 与 [data](../../from-estree/design/data.md) 定义 Oxc 扩展。
- JSX/TS 可在目标拓扑中有多个私有文件，但不能拆成没有 depth 的字段转发层；不新增 language adapter。

## 局部验收

- JSX fragment/member/attribute/child、TS generic/mapped/conditional/union/type literal、namespace/enum/ambient/declaration 与基线 semantic/codegen/reparse 一致。
- retained TSX happy path 只走原 `from_estree`；完整 JSX/TS 边界由临时同版 Oxc harness 重放。
- 所有 Rust/测试/生成代码文件物理行数≤300。

## 风险

TS/JSX 与 expression 的互递归可能制造新的 shallow module；必要时按 topology 合并递归族，不以文件数量作为完成标准。
