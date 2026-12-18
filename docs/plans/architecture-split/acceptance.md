# 总体验收

本文件把原始要求映射到拆分任务。通过所有 task 的局部验收仍不等于完成；必须完成本表的最终集成检查。

## 要求覆盖

| 要求 | 任务 | 总体验收证据 |
| --- | --- | --- |
| A1 Oxc-only 输入 | T01–T06 | 同版 `oxc-parser 0.156.0` 真实 Program object 直入；不接收其他 producer 作为承诺范围 |
| A2 单一公开入口与生命周期 | T01、T06 | 独立 Node-API callback 仍调用 `from_estree`，AST 只在调用方 arena 有效期内使用 |
| A3 删除通用 ESTree/JSON 路径 | T02、T03、T06 | 源码检查无 serde/json/整树 mirror；输入字段仍直接读取并构造 Oxc AST |
| A4 source/metadata 语义 | T02、T06 | UTF-16/UTF-8、range、source omission、comments、hashbang、directives、raw 和对象编辑场景不回归 |
| A5 语言覆盖 | T04、T05、T06 | JS、JSX、TS、TSX、d.ts、CommonJS 通过 semantic、codegen 和同版重解析 |
| A6 架构质量 | T01–T06 | 候选 module 通过 deletion test；interface 小于 implementation；测试通过 seam；没有假想第二 adapter |

## 架构验收

- 每个实际落地的 module 都有一个明确 interface，caller 不需要知道其全部 implementation 细节。
- source 和 input 的规则具有 locality：同一类错误只需在一个 module 修复。
- expression、TS、JSX 的拆分提供 leverage：多个 caller 复用同一 conversion 规则，而不是复制字段传递。
- 若某个候选只导致文件移动或参数转发，记录为不落地；不能用目录数量冒充 depth。
- 新增内部 seam 的测试只断言可观察 Oxc AST、semantic、codegen 或诊断结果，不测试内部函数名称。

## 行为与兼容验收

1. 从同一版 Oxc parser 获得代表性 JS module 和 TSX object，传入 `program`、comments、sourceText，比较拆分前后 AST 角色和生成代码。
2. 临时验证 source omission、hashbang duplicate comment、CRLF/emoji、孤立代理项、range mismatch、BigInt、RegExp、elision、CommonJS、TS directive 和 JSX role。
3. 对故障注入验证缺字段、错误 ValueType、sparse hole、循环引用、深度/节点预算和 N-API getter 异常路径。
4. 用 Rust 1.97 和可用稳定版执行 fmt、check、Clippy、doc、package；检查 package 内容没有 test-only shim 和临时报告。
5. 检查公开 README、既有 from-estree 文档和新计划链接无断链，且没有两个相互冲突的权威架构计划。

## 测试政策

代码阶段按 unstable 处理。retained suite 只保留公开 seam 的 JS 与 TSX happy paths；完整要求的错误和边界验证可用临时检查。有效测试代码比例以全项目 T/(P+T) 计算，理想不超过 15%，硬上限 30%。
