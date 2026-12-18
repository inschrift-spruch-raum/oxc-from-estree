# W3 规则清单与生成器

[需求](../README.md) R2 R4　依赖 W1

阅读[确定生成与发布边界](../design/architecture.md)，用[契约](../design/contracts.md)校对可观察行为。按[映射规则](../design/data.md)核查分支。

## 实施范围

建立绑定到锁定 Oxc 版本 `oxc-types`/Rust AST 定义/正向标记的版本化映射清单、N-API handle 字段读取规则和生成工具。以二元表达式和声明 id 走常规属性读取与手写槽位分派，生成代码直接从当前 Oxc 输出 JS node handle 读取子字段并调用 Oxc 构造器；不创建通用 Rust ESTree 节点树。只生成 Oxc parser 输出 profile 实际可达的分支，其他 ESTree 生产者专属字段不进入目标。提供 W4 至 W7 共用接口。未完成的 Oxc 输出分支在开发期明确报错。

## 局部验收

连续生成两次比较内容，模拟锁定 Oxc 版本类型定义新增字段、同名多角色及缺失规则，确认工具能定位差异。确认所有生成递归函数都使用 W2 的 scoped handle 和 path context，且无 JSON/Serde/中间 mirror 依赖。

本包仅直接检查，不单独保留测试。遵守[全项目预算](../README.md)，临时样例验证后移除。结果交给[总体验收](../acceptance.md)。
