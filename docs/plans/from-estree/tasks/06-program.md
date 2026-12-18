# W6 Program、语句、类与模块

[需求](../README.md) R1 R2 R3 R4　依赖 W5

阅读[组装公开输出和错误](../design/contracts.md)，用[契约](../design/contracts.md)校对可观察行为。按[映射规则](../design/data.md)核查分支。

## 实施范围

补齐控制流、循环、异常、标签、类、静态块、模块及剩余 JS 分支。连接语句递归与根构造，装配注释、hashbang、原文及 SourceType，导出库入口。处理模板 add 与其示例测试，先核实是否有外部使用，已有调用时保留兼容。

## 局部验收

由 Node 测试宿主用锁定版本 Oxc parser 生成 script 和 module 的 `program` 对象，分别传入 test-only N-API addon。同步回调调用转换并检查根字段、类私有名、循环赋值、导入导出与作用域；确认输入 JS handles 不被保存、Program 在 arena 有效时可供 semantic/codegen 使用。保留一个由 Oxc parser 生成的真实 JS 模块成功路径。

仅保留上文成功路径。遵守[全项目预算](../README.md)，临时样例验证后移除。结果交给[总体验收](../acceptance.md)。
