# 设计索引

本目录只记录拆分所需的架构事实和决策；具体实现 interface 在用户选择候选并完成 grilling 前不定稿。

| 文件 | 回答的问题 | 读者 |
| --- | --- | --- |
| [architecture.md](architecture.md) | 当前单文件的职责簇、依赖方向、候选深模块和实施顺序是什么？ | 实施者、评审者 |
| [decisions.md](decisions.md) | 哪些约束已确定，哪些选择等待用户，为什么不先做公开 adapter？ | 计划维护者、后续架构评审 |

## 复用的权威文档

- Oxc 输入、arena、Node-API scoped handle、位置和错误契约复用 [from-estree contracts](../../from-estree/design/contracts.md)。
- 节点角色和字段映射复用 [from-estree data](../../from-estree/design/data.md)。
- 现有术语增量复用 [from-estree glossary](../../from-estree/design/glossary.md)；根目录目前没有 `GLOSSARY.md`，本计划不复制一份术语表。
- 当前没有 `docs/adr/`，因此没有 ADR 冲突需要重开。若用户在候选选择后提出不可逆取舍，再单独记录 ADR。

## 省略的设计主题

- `contracts.md`：本轮明确不先提出新的公开 interface；外部转换契约继续由既有 from-estree 文档负责，选定候选后再在其任务中补充 private seam 约束。
- `flows.md`：没有新增异步、重试、持久化或 UI flow；同步 callback 和错误路径由既有契约及总体验收覆盖。
- `data.md`：不改变 Oxc AST 数据含义、持久化结构或迁移；arena 关系属于既有契约。
- `ui.md`：产品没有 UI；架构候选以临时 HTML 报告呈现，不进入产品。
- `glossary.md`：没有新增领域术语，只引用既有计划术语和 codebase-design 架构词汇。
