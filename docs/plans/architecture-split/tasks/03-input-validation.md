# T03 N-API input / validation module

**覆盖要求**：A1、A3、A4、A6。**依赖**：T01；实现通常在 T02 的 source seam 稳定后进行。

## 交付物

- 收拢 dynamic `Object`/`Unknown`/`Array` 读取、required/optional/null/undefined 区别、ValueType 检查、路径错误、数组长度和 sparse hole 检查。
- 收拢节点预算、递归深度和 active ancestor cycle tracking；保持 N-API 异常原样传播。
- 保持 scoped handle 只在同步 callback 内存在；不把 handle、Proxy 或 input mirror 存入 Oxc AST。
- 让语法 reader 只描述字段角色和 child conversion，不重复写字段访问仪式。

## 设计链接与实现边界

- 阅读 [架构顺序](../design/architecture.md) 的阶段 2、既有 [N-API contract](../../from-estree/design/contracts.md) 和 [input task](../../from-estree/tasks/02-input.md)。
- 只做一个 private Node-API adapter；不为假想的第二 runtime 创建公开 interface。
- 不把 input module 变成通用 ESTree 解析器；未知 Oxc type 仍按路径报错。

## 局部验收

- 真实 Oxc object 通过成功路径；故障注入覆盖缺字段、错误类型、null、sparse hole、cycle 和 budget。
- getter/Proxy/N-API 访问异常传播行为与既有契约一致。
- Node-API addon 仍能在同一 callback 中运行 semantic/codegen。

## 风险

把 Context 拆成多个浅 reader 会增加参数传递并损害 locality。以重复知识是否真正收进一个 module 为 gate；若只有一个 adapter 的 seam 仍无法缩小 interface，则保留 private helper，不强行公开。
