# T04 expression / literal module

**覆盖要求**：A1、A3、A4、A5、A6。**依赖**：T02、T03；必须先完成或明确冻结 source/input private seam。

## 交付物

- 收拢 expression dispatch、assignment target、operator、member、array/object、call/new、template、dynamic import 和 child recursion。
- 收拢 String/Number/BigInt/RegExp raw 规则、Oxc decimal BigInt、RegExp pattern/flags、Infinity、孤立代理项和 elision。
- 由父级只提供目标槽位和 conversion context；literal、operator precedence 和 assignment target 的细节留在 implementation 内。
- 保持直接构造 Oxc AST，不重新解析源码、不序列化输入树。

## 设计链接与实现边界

- 阅读 [架构阶段 3](../design/architecture.md)、既有 [mapping data](../../from-estree/design/data.md) 和 [expression task](../../from-estree/tasks/04-expressions.md)。
- 这是最高风险的互递归 module；不按函数数量机械拆成 literal/operator/target 多个公开 module。
- 若 deletion test 证明某个 helper 删除后复杂度只是转移，保持为 expression module 的 private implementation。

## 局部验收

- Oxc JS/TS object 通过 semantic/codegen/reparse；临时样例覆盖 BigInt、RegExp、Infinity、raw、template、assignment target、elision 和 invalid target。
- 修改 input AST 后，输出遵循对象字段而不是原始 source 的旧值。
- retained JS/TSX tests 不需要了解 expression module 内部函数。

## 风险

expression、TS literal 和 JSX expression container 互相依赖；错误的 interface 会导致 arena 类型、target slot 或 Context 状态泄漏。若 caller 仍需传递十几个实现字段，回退到更深的 private conversion context。
