# 总体验收

完成所有职责切片并集成后，执行本文件的全量验收。长期 retained test 与本次必须通过的完整验证矩阵是两项不同要求。

## 要求覆盖

| 要求 | 任务 | 总体验收证据 |
| --- | --- | --- |
| A1 Oxc-only 输入 | T01–T06 | 真实 `oxc-parser 0.156.0` Program object 原样进入现有 crate-root 转换接口，无其他 producer 承诺 |
| A2 Rust/Node-API API 不变 | T01、T02、T06 | 编译级 public signature/path diff；N-API 名称/参数/同步调用与错误传播验证 |
| A3 所有职责一次迁移 | T02–T06 | 全部目标 module 同一整体迁移，无单候选 partial delivery |
| A4 每个产品代码文件 ≤300 行 | T02–T06 | 行数 checker 扫描提交代码文件；含格式化后空行、注释、测试和生成代码，最大值≤300 |
| A5 不回归 Oxc 输出/语义 | T03–T06 | JS/JSX/TS/TSX/d.ts/CommonJS AST、semantic、codegen/reparse 与基线等价 |
| A6 source/span/comment/raw contract | T03、T06 | UTF-16/UTF-8、range、source omission、comments、hashbang、directives、raw、对象编辑行为与基线一致 |
| A7 无通用 ESTree/JSON 路径 | T03–T05 | 源码审查确认直接读 Node-API handles 并在调用方 arena 构造 Oxc AST |
| A8 全量测试和工具检查 | T01、T06 | 完整临时 Node harness、Rust 1.97/stable、fmt/check/clippy/doc/package 全部通过 |

## 完整迁移验收

### API 不变

- 对比迁移前后 crate-root Rust 公共 API，包括 `from_estree`、`Options` 和所有导出的类型路径、可见性、参数/返回签名。
- 独立 Node shim 调用原导出，核对 export 名、参数顺序、同步回调和错误传播；不得新增 wrapper 来掩盖变化。
- 对同一 Oxc 输入对比输出 AST 角色、semantic analysis、codegen、重解析结果以及 span、comments、hashbang、trivia 行为。

### Oxc/Node 验证矩阵

使用 `oxc-parser` 与 `@oxc-project/types` 0.156.0 产生对象，Node.js 24.x / Node-API shim 验证：

- JS、JSX、TS、TSX、`.d.ts` 和 CommonJS top-level return。
- Oxc semantic analysis、codegen、生成代码重解析和 AST 结构比较。
- 修改 AST object 后输出以对象为权威；无 source、comments/hashbang 去重、UTF-16→UTF-8、range 校验和孤立代理项。
- BigInt、原生与非法 RegExp、Infinity、数组 null elision、directive/null、import/export attributes/phase。
- JSX intrinsic/reference/this roles、nested member/attribute/child；TS ambient/global/module/type/signature/declaration。
- 缺字段/错误类型/sparse hole/cycle/节点与递归上限/Node-API getter 异常；嵌套表达式深度 80、240、520。
- JS/TSX happy paths 作为 retained suite；其他重场景通过同版 Oxc 临时 harness 重放，验证后不留下超范围 retained tests。

### Rust、Cargo 与发布验证

- Rust 1.97.0 与已验证的 stable 1.100.0 均通过 offline locked check；另运行 fmt、Clippy、doc。
- `cargo package --list` 包含所有 `src/**/*.rs` module；不包含临时 Node shim/harness 或构建产物。实际 crate package 后自校验成功。
- 运行 `git diff --check`；对所有纳入仓库的产品代码文件按物理行数扫描，每个文件≤300行。
- 如果 Clippy 仍有 warning，记录它们但不得掩盖编译/测试失败；当前实现已知有约 159 项 pedantic/style warnings，达到退出成功不代表 API/行为验证可省略。

## Architecture 与测试政策

- 每个 module 有一个 private interface，调用者不暴露内部实现细节；source/input 规则具 locality，expression/TS/JSX 规则具有 leverage。
- 每个 module 通过 deletion test；只移动代码、只拆目录而复杂知识仍泄漏的拆分不通过。
- Retained tests 仅保留 JS/TSX happy path；错误和边界检查使用全量临时 harness。test-code ratio 仍按有效源码行计数，与 300 物理行限制分开计算。
