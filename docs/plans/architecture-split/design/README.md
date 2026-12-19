# 设计索引

本目录记录一次整体迁移所需的架构现状、目标文件拓扑和已确认决策；外部 interface 保持不变。

| 文件 | 回答的问题 | 读者 |
| --- | --- | --- |
| [architecture.md](architecture.md) | 当前责任簇、共享状态和真实技术依赖是什么？ | 实施者、评审者 |
| [topology.md](topology.md) | 完整目标目录/文件负责什么，300 行上限如何满足？ | 迁移实施者、验收者 |
| [decisions.md](decisions.md) | 哪些设计决策已经由用户确认，哪些内部选择交由实现者？ | 全体实施者 |

## 复用的权威文档

- Oxc 输入、Rust/Node-API contract、arena、scoped handle、错误及位置行为复用 [from-estree contracts](../../from-estree/design/contracts.md)。
- 节点角色与字段映射复用 [from-estree data](../../from-estree/design/data.md)。
- 领域术语增量复用 [from-estree glossary](../../from-estree/design/glossary.md)；根目录没有 `GLOSSARY.md`，本计划不复制一份 glossary。
- 当前没有 `docs/adr/`；没有发现 ADR 冲突，也没有新增不可逆领域取舍需要 ADR。

## 省略的设计主题

- `contracts.md`：不改变外部或转换语义 contract；继续引用既有 from-estree contracts，避免双重权威。
- `flows.md`：同步解析/转换 flow 不变，无新增异步、重试、持久化或 UI flow。
- `data.md`：Oxc AST 数据含义和 arena 生命周期不变；字段映射继续由既有 data 文档负责。
- `ui.md`：产品无 UI，架构报告为系统临时文件。
- `glossary.md`：没有新增领域概念，使用已有术语即可。
