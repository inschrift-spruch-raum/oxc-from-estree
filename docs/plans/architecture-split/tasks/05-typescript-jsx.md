# T05 TypeScript / JSX language modules

**覆盖要求**：A1、A4、A5、A6。**依赖**：T02、T03、T04；分析可并行，实施后置。

## 交付物

- 按真实 Oxc 递归族收拢 JSX names/attributes/children/fragments 和 TS types/modules/declarations/type parameters。
- 保持 JSX `JSXIdentifier` 的 intrinsic/reference/this 角色恢复、TS/JSX 与 expression 的 private interop、d.ts 和 TSX 的 SourceType flags。
- 让父级 dispatch 只知道语言族转换责任，不知道每个 TS/JSX 字段的读取和构造细节。
- 若拆成两个 module 后仍共享完整 Context，重新调整 seam；不以文件分割作为完成标准。

## 设计链接与实现边界

- 阅读 [架构阶段 4](../design/architecture.md)、[mapping data](../../from-estree/design/data.md) 和既有 [W7](../../from-estree/tasks/07-extensions.md)。
- JSX 和 TS 可以是两个 module，也可以保留在一个 language module；选择取决于实际 dependency graph 和 depth，不预先固定文件名。
- 不引入独立 ESTree language adapter；仍然只接受同版 Oxc object。

## 局部验收

- Oxc JSX fragment/member/attribute、泛型 TSX、mapped/conditional/union/type literal、namespace、enum、ambient module 和 declaration fixtures 通过。
- semantic/codegen/reparse 结果与拆分前一致；JSX unresolved reference 角色和 TS module body/directive 行为不变。
- retained TSX happy path 仍只穿过公开 from_estree seam。

## 风险

TS/JSX 与 expression 的互递归可能重新制造 shallow module。发现 caller 需要了解内部 Context 时，应合并回更深的 language/convert module，而不是增加 adapter 数量。
