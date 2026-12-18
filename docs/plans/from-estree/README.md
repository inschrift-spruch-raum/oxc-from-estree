# JS ESTree → Oxc AST 实施计划

实际实现以 `implement-direct-estree` 为蓝本，集中在[库源码](../../../src/lib.rs)。W3 的字段分派和节点构造由该文件承载。当前入口、支持版本和调用示例见[使用说明](../../../README.md)。

用户目标 R1 来自“本项目希望实现 JS ESTree → Oxc AST”。方向与 [Cargo 包说明](../../../Cargo.toml) 一致。本计划把输入限定为 W1 锁定版本 Oxc `oxc-parser` 公共 JS API 生成的 ESTree `Program` 对象；不承诺兼容其他 ESTree 生产者。R2 至 R4 是落实目标的设计选择。

|编号|交付结果|
|---|---|
|R1|调用方把 W1 锁定版本的 Oxc `oxc-parser` 公共 JS API 生成的真实 ESTree Program object 作为首参交给同步 Node-API/Rust 入口；该结果的 `comments` 和原始 source text 可作为独立可选参数。Rust 按字段读取并在调用方 arena 中构造可继续处理的 `oxc_ast::ast::Program<'a>`。本转换器不把对象编码成 JSON，不经 `serde_json::Value` 或整树镜像。|
|R2|覆盖所锁定 Oxc 版本实际生成的 ESTree 对象分支，包括该 parser 支持的 JS、JSX、TS、TSX 和声明文件输出；不要求实现独立 ESTree 规范或其他生产者的扩展。按字段角色恢复语义。|
|R3|保留可恢复的源码、位置、注释与特殊字面量。明确缺失信息时的行为。|
|R4|输入有误能定位，输出可安全交给语义分析、序列化和代码生成。JS 句柄只在有效的同步 N-API 调用中使用，`Program` 作为 Rust 值留在 Rust 调用方。将项目 MSRV 提升并固定为 Rust 1.97.0，再作为 Rust crate 打包。|

## 实施路线

先读[设计索引](design/README.md)，按[接口](design/contracts.md)和[逆向映射](design/data.md)实施。Rust crate 导出同步转换函数，接收调用方从匹配版本的 Oxc `parseSync(...).program` 取得的 Program object handle，并直接逐字段构造 Oxc AST。Oxc 自己把解析结果材料化为 JS object 的过程属于生产者，不属于本转换器的数据路径；本转换器不做 JSON 编解码，也不建立整树副本。外层 N-API adapter 属于消费方/测试宿主；Rust 函数返回 `Program<'a>` 给同一回调中的 Rust 调用方。常规映射由工具生成，语法角色和信息缺失交给专用转换。

|工作包|依赖|
|---|---|
|[W1 版本与范围](tasks/01-baseline.md)|无|
|[W2 N-API 对象读取和来源处理](tasks/02-input.md)|W1|
|[W3 规则清单与生成器](tasks/03-generate.md)|W1|
|[W4 表达式与字面量](tasks/04-expressions.md)|W2 W3|
|[W5 声明、模式与函数](tasks/05-bindings.md)|W4|
|[W6 Program、语句、类与模块](tasks/06-program.md)|W5|
|[W7 JSX、TypeScript 和声明文件](tasks/07-extensions.md)|W5|
|[W8 全链路验收与交付](tasks/08-integration.md)|W6 W7|

W2 与 W3 并行，W4 和 W5 依次建立递归构造能力，W6 与 W7 可并行。W8 汇合后逐行通过[总体验收](acceptance.md)才算交付。运行时按 Node-API 设计；浏览器 WebAssembly 不在本次边界内。

## 验证范围

阶段按不稳定处理。保留测试仅走公开转换入口的代表性成功路径：由锁定版本 Oxc parser 生成的一个 JS 模块和一个 TSX。通过 test-only N-API shim 传入 Oxc 生成的真实 JS 对象；其他场景用同一 parser 的临时输出或直接验证。全项目按有效代码行 T/(P+T) 计算，T 包含测试辅助和生成测试数据的代码，P 为产品代码。两者均排除空行、注释、文档、生成物及第三方源码。模板测试基线明显超过 30% 硬上限；W1 精确复算，W8 只清理确认属于模板的 `add` 样例并复算，不能删其他测试或人为增加产品代码。目标 ≤15%，硬上限 30%。
