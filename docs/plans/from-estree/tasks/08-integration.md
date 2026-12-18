# W8 全链路验收与交付

[需求](../README.md) R1 R2 R3 R4　依赖 W6 W7

阅读[检查版本、生成结果和独立使用](../design/architecture.md)，用[契约](../design/contracts.md)校对可观察行为。按[映射规则](../design/data.md)核查分支。按[术语](../design/glossary.md)统一文档。

## 实施范围

合并规则并重新生成，关闭锁定 Oxc parser 输出 profile 的所有未实现分支。执行总体验收，修复差异并复查。补齐 Rust API 文档、直接 Node-API callback 消费示例、输入支持表、错误处理、升级说明和术语。确认 crate 包含生成代码和 napi-rs 句柄依赖配置；独立 Node 示例把锁定版本 Oxc parser 生成的 `program` 直接传给测试 addon，中间不做序列化或整树复制。

## 局部验收

Node 测试宿主用锁定版本 Oxc parser 生成 `program`，连同该次调用返回的 `comments` 与原始 `sourceText` 传入 test-only addon。同步 `#[napi]` 回调调用 Rust 转换函数获得 `Program<'a>`，在同一回调中运行语义分析和代码生成，仅把生成代码返回 JS。确认转换路径无 JSON 编解码、`serde_json::Value` 或整树镜像；核查 Oxc 输出的任意精度 BigInt、crate 内容与测试预算。保留一个由 Oxc parser 生成的代表性 TSX 成功用例，测试 addon 不进入发布库。

仅保留上文成功路径。遵守[全项目预算](../README.md)，临时样例验证后移除。结果交给[总体验收](../acceptance.md)。
