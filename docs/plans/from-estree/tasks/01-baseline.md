# W1 版本与范围

[需求](../README.md) R1 R2 R4　依赖 无

阅读[核实构建和发布约束](../design/architecture.md)，用[契约](../design/contracts.md)校对可观察行为。

## 实施范围

确认产品 crate 的 `Cargo.toml` 声明 `rust-version = "1.97"`，以 Rust 1.97.0 为最低验证工具链，核实 Oxc 0.156.0、匹配版本的 `oxc-parser` 公共 JS API 与 napi-rs v3 scoped dynamic-value APIs 及其传递依赖均可构建，并记录解析结果；不再以 Rust 1.96 作为支持目标。若仓库配置 CI，则确保其最低工具链 job 使用 1.97.0；同步维护最低版本说明。锁定对应的 Oxc parser、AST crate 和类型包版本，记录支持的解析选项及 `parseSync(...).program`、同一次 parse 调用返回的 `comments` 与原始 sourceText 参数的来源；不把其他 ESTree 生产者、raw/lazy transfer 输出列为支持对象。核实 builder、allocator、JSStrBuilder/Utf16String、Oxc 输出必需 BigInt decimal 字段、RegExp regex 元数据、注释、语义初始化、N-API ValueType 检查，以及独立 Node-API 集成测试 harness 构建方式。记录所选 napi-rs/Oxc binding 对 Node.js 的最低运行时要求；BigInt 读取使用 Oxc 输出的 decimal 字段，不引入额外 Node-API feature 要求。验证转换函数可在同步 callback 中接受 Oxc 生成的 JS object handle 并把 Program<'a> 返回给 Rust 调用方。

## 局部验收

由独立 Node 测试宿主用锁定版本 Oxc `parseSync` 解析空源码，将生成的 `program` 传给 test-only `#[napi]` 回调，在 Rust 中构造空 Program 并运行语义分析与代码生成。记录 parser 输出 profile、编译结果、scoped handle 生存期和兼容差异，确认没有来自本机目录的依赖；精确重算测试代码占比，并确认 `add`/`it_works` 是可替换的模板示例后再在 W8 清理。

本包仅直接检查，不单独保留测试。遵守[全项目预算](../README.md)，临时样例验证后移除。结果交给[总体验收](../acceptance.md)。
