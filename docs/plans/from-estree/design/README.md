# 设计索引

先读[术语](glossary.md)与[输入输出](contracts.md)，明确调用方能提供什么。输入仅限架构文档锁定版本 Oxc `parseSync(...).program` 的默认 ESTree 对象及同一次 parse 调用的 comments/sourceText。维护者读[架构与版本选择](architecture.md)，节点实现者读[逆向映射](data.md)。[前期调研](../../../../RESEARCH_OXC_ESTREE.md)说明官方正向路径，提交与本次本地对照不同。

同步 N-API 句柄读取、失败处理和版本决策分别归入架构与接口。设计以 napi-rs v3 scoped values 为依据：[Env 与低层值](https://napi.rs/docs/concepts/env)、[值类型与对象转换](https://napi.rs/docs/concepts/values)、[方向与所有权表](https://napi.rs/docs/concepts/type-conversions)、[生命周期迁移说明](https://napi.rs/docs/more/v2-v3-migration-guide)。`#[napi(object)]` 会把 JS object 字段转换为拥有型 Rust 记录（整树输入会形成对应 Rust 镜像），故不用于 AST 输入；本项目直接使用动态 scoped handles。纯 Rust 单元测试无法伪造 Node-API Env/JS handles；W1 建立可运行的 test-only napi-rs native addon/Node harness，W8 端到端运行它，但这个 shim 不进入发布库。无独立 UI、存储、异步编排或迁移，故无需相应专题。
