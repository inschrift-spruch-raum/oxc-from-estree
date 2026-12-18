# 术语增量

项目目前没有术语表。下列为实施设计用语，W8 在公开 API 文档统一使用，若届时已有项目术语表则合并到该表。

|用语|定义及边界|依据和状态|
|---|---|---|
|目标槽位|父节点字段要求的 Rust 类型及语法角色，例如声明 id 和赋值左值。与输入 type 共同决定构造器。|[官方 AST](https://oxc.rs/docs/learn/architecture/parser.md)区分标识符角色，项目设计已选定|
|映射清单|按输入节点、槽位和字段记录目标、规则及验收样例的版本化清单。|W1 建立，具体覆盖随选定版本核实|
|N-API 句柄|napi-rs 中指向当前 Node-API callback 内 JavaScript 值的 scoped handle；不是 Rust 所有权对象，不能保存进 AST 或跨回调/线程。|[napi-rs Env 与 low-level values](https://napi.rs/docs/concepts/env)、[v2→v3 migration](https://napi.rs/docs/more/v2-v3-migration-guide)；W1 锁定 API|
|Program arena 生命周期|Oxc `Program<'a>` 中的 arena 分配字段和源码借用必须在 allocator 有效期间使用；JS 值句柄的生命周期独立且更短。|[Oxc Program builder](https://github.com/oxc-project/oxc/blob/564559dd11ed452996edb27f5d45ab65f6704f60/crates/oxc_ast/src/generated/ast_builder.rs#L39-L62)；W2、W8 验证|
|JS 字符串字段|Oxc `JSStr` 使用 WTF-8 保留孤立代理项；`Program.source_text` 仍是 Rust UTF-8 `&str`，不能含孤立代理项。|[Oxc JSStrBuilder](https://github.com/oxc-project/oxc/blob/564559dd11ed452996edb27f5d45ab65f6704f60/crates/oxc_str/src/js_str_builder.rs#L114-L132) 和 [JSStr](https://github.com/oxc-project/oxc/blob/564559dd11ed452996edb27f5d45ab65f6704f60/crates/oxc_str/src/js_str.rs#L24-L44)；W2 验证|
