# 总体验收

从[路线图](README.md)进入。下列均为实施期检查场景，本次规划没有运行产品测试。W8 汇总版本、输入、期望、实际、差异和处置记录。

|需求|责任工作包|必验场景|
|---|---|---|
|R1|[W1 版本与范围](tasks/01-baseline.md)、[W2 N-API 对象读取和来源处理](tasks/02-input.md)、[W4 表达式与字面量](tasks/04-expressions.md)、[W6 Program、语句、类与模块](tasks/06-program.md)、[W7 JSX、TypeScript 和声明文件](tasks/07-extensions.md)、[W8 全链路验收与交付](tasks/08-integration.md)|A、B、E|
|R2|[W1 版本与范围](tasks/01-baseline.md)、[W3 规则清单与生成器](tasks/03-generate.md)、[W4 表达式与字面量](tasks/04-expressions.md)、[W5 声明、模式与函数](tasks/05-bindings.md)、[W6 Program、语句、类与模块](tasks/06-program.md)、[W7 JSX、TypeScript 和声明文件](tasks/07-extensions.md)、[W8 全链路验收与交付](tasks/08-integration.md)|B、C|
|R3|[W2 N-API 对象读取和来源处理](tasks/02-input.md)、[W4 表达式与字面量](tasks/04-expressions.md)、[W5 声明、模式与函数](tasks/05-bindings.md)、[W6 Program、语句、类与模块](tasks/06-program.md)、[W7 JSX、TypeScript 和声明文件](tasks/07-extensions.md)、[W8 全链路验收与交付](tasks/08-integration.md)|C、D|
|R4|[W1 版本与范围](tasks/01-baseline.md)、[W2 N-API 对象读取和来源处理](tasks/02-input.md)、[W3 规则清单与生成器](tasks/03-generate.md)、[W5 声明、模式与函数](tasks/05-bindings.md)、[W6 Program、语句、类与模块](tasks/06-program.md)、[W7 JSX、TypeScript 和声明文件](tasks/07-extensions.md)、[W8 全链路验收与交付](tasks/08-integration.md)|A、D、E|

## A · 原生对象直入

独立 Node 测试宿主调用锁定版本 Oxc `parseSync`，把已生成的 `program` 对象、该次调用返回的 `comments` 与原始 `sourceText` 传给 test-only napi-rs addon。Oxc 自己生成 JS 对象；从该对象进入 Rust 后，转换器不使用 `JSON.stringify`、`JSON.parse`、`serde_json` 或整树副本。同步 `#[napi]` 回调调用 Rust 转换函数取得 `Program<'a>`，在同一 arena 生命周期内运行语义分析和代码生成，仅将生成代码传回 JS。用最低支持工具链 Rust 1.97.0 和当前稳定工具链检查依赖解析、构建、文档示例、测试、格式与 Clippy，确认声明的 MSRV、生成文件的可复现性和测试代码比例。

## B · 树的权威性

用锁定版本 Oxc parser 解析 `const x = obj.x + x2`，只把末尾引用改成 y，原文保持不变。要求声明与属性仍为 x，引用为 y，生成代码和语义引用表都反映修改。另从同一 parser 的 script/module 输出验证默认值、函数、解构和导出；不使用独立标准 ESTree 生产者。

## C · 覆盖与差异

从锁定版本 Oxc parser 的 JS、JSX、TS、TSX、声明文件样例获得默认 `program` 输出。逐项覆盖该输出 profile 的映射清单所有分支和特化字段，核对遗漏数为零。对原始 Oxc 输出与转换结果分别运行同版 Oxc parser 基准和反向构造流程，比较内部角色、字面量、指令、声明和引用关系。将输出副本换算回 UTF-16 后再序列化，规范化 Oxc 输出中允许变化的 `parent`、可选 range 和等价拼写，逐路径比较。任何其他差异逐项解释并修正。代码输出重新解析后核对等价结构和诊断。

## D · 位置信息与错误

用锁定版本 Oxc parser 生成的对象覆盖中文、emoji、CRLF、hashbang、行块注释和纯注释，按 UTF-8 字节 span 回切核对。分别验证 `range` 关闭时的 `start`/`end`、开启时二者与 `range` 的一致性，以及省略原始 `sourceText` 时使用空字节 span、禁用源码切片。覆盖超 u128 的 BigInt、RegExp 的 `regex.pattern/flags`、数组中的显式 null 空位、转义字符串值中的孤立代理项及 Oxc 实际生成的模板和数值边界。

另取 Oxc 的有效输出做受控故障注入，覆盖未知 `type`、缺失必需字段（含 `start`/`end` 和 `bigint`）、非法赋值目标、冲突位置、结构循环和资源超限；检查[错误类别与字段路径](design/contracts.md)。这些样例只验证失败行为。

## E · 回归与交付

从干净工程按 Rust API 示例复现 A 至 B，确认只需 Node-API 句柄与目标 Oxc 依赖，不依赖同级源码检出。对照 W1 的兼容表逐项验证，检查原有公开入口的处理记录。确认测试用 shim 不进入发布库。清理临时用例。没有既有转换数据需要迁移，无发布操作。
