# W7 JSX、TypeScript 和声明文件

[需求](../README.md) R1 R2 R3 R4　依赖 W5

阅读[还原扩展语法与扁平字段](../design/data.md)，用[契约](../design/contracts.md)校对可观察行为。按[映射规则](../design/data.md)核查分支。

## 实施范围

覆盖清单中的 JSX、TS、TSX、声明文件和 Oxc 专用扩展，补齐共享节点的 TS 字段。与 W6 分文件维护扩展模块和规则片段，统一生成由 W8 负责。

## 局部验收

从锁定版本 Oxc parser 生成 JSX fragment、泛型 TSX、装饰器参数属性、类型导出、签名和 ambient module 对象，核对字段归属、源类型和 JS/TS 模式下的诊断；不以其他 ESTree producer 的对象形状作验收输入。

本包仅直接检查，不单独保留测试。遵守[全项目预算](../README.md)，临时样例验证后移除。结果交给[总体验收](../acceptance.md)。
