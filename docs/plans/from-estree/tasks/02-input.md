# W2 N-API 对象读取和来源处理

[需求](../README.md) R1 R3 R4　依赖 W1

阅读[直接对象入口与位置约束](../design/contracts.md)，并按已锁定的 napi-rs 句柄 API 实现。

## 实施范围

实现 napi-rs 同步 N-API 入口与 scoped Unknown/Object/Array 读取器，输入限定为锁定版本 Oxc `parseSync(...).program` 默认输出：直接访问字段并构造 Oxc 节点，不生成 JSON 字符串、serde_json::Value 或中间 Rust ESTree 树。提供 Oxc 输出中的必需/可选字段、null/undefined/type、必需的 `bigint` decimal string 到 Oxc 十进制 Str、缺失即路径错误、RegExp pattern/flags、`Utf16String` 到 Oxc `JSStrBuilder::push_utf16`、路径诊断和预算原语。Oxc 输出的数组 elision 用 null 表示；测试故障注入的 sparse hole 只用于错误边界。保留 AST 字符串值中的 lone surrogate；调用方传入的原始 sourceText 进入 Oxc `&str` 前单独校验孤立代理项并建立 UTF-16→UTF-8 位置表；处理同一次 parse 调用返回的注释。每个需要的字段只读取一次，句柄不得离开回调。

## 局部验收

由 Node 测试宿主调用锁定版本 Oxc `parseSync`，把输出的 `program`、`comments` 和原始 `sourceText` 直接传给 test-only napi-rs addon。核对必需的 `start`/`end`、可选 `range`、UTF-16 到 UTF-8 字节偏移的转换及省略源码时的空字节 span。用真实输出验证超 u128 的 BigInt 和其他字面量；在单独取得的 Oxc 输出上注入缺失字段、冲突位置和结构循环，核对失败路径。实测句柄生命周期与转换性能。

本包仅直接检查，不单独保留测试。遵守[全项目预算](../README.md)，临时样例验证后移除。结果交给[总体验收](../acceptance.md)。
