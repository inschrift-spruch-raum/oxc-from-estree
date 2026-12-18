# W4 表达式与字面量

[需求](../README.md) R1 R2 R3　依赖 W2 W3

阅读[处理表达式判别和词法信息](../design/data.md)，用[契约](../design/contracts.md)校对可观察行为。按[映射规则](../design/data.md)核查分支。

## 实施范围

实现所有表达式、运算符、链、属性、数组、模板、调用、动态导入和特殊字面量。提供函数、类、模式、JSX、TS 的分派入口，具体构造由后续对应包完成。

## 局部验收

从锁定版本 Oxc parser 生成的真实 `program` 对象取得 `obj.x + obj[x]`、含 elision 的数组、任意位宽 BigInt decimal 字段、RegExp `regex.pattern/flags` 元数据、可选调用与模板，核对 Oxc 输出变体、值、raw、span 和重输出，确认直接分派没有字符串化修复步骤。

本包仅直接检查，不单独保留测试。遵守[全项目预算](../README.md)，临时样例验证后移除。结果交给[总体验收](../acceptance.md)。
