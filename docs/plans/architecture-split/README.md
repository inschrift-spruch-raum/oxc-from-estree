# Oxc ESTree 转换器架构拆分计划

> 状态：候选待选择；本计划只描述拆分路线，不修改产品实现。推荐先做 `source / position / comment` module。

## 目标与完成结果

把当前单文件 Oxc ESTree 反向转换器逐步拆成具有真实 seam 的 deep module，同时保持调用方看到的转换入口、Oxc 输入契约和语义结果不变。完成后，维护者能在一个 module 中定位 source/position、N-API 读取、表达式字面量或语言族问题；调用方仍只需要同一个同步入口和同一个 arena 生命周期。

最终完成标准：

- `from_estree`、`Options` 和 Oxc `0.156.0` 输入契约保持兼容；不引入通用 ESTree 生产者兼容层。
- source、position、comment 规则不再泄漏到每个转换族；N-API 句柄只在同步调用内读取；表达式和语言族的递归仍直接构造 Oxc AST。
- 每个新增 module 的 interface 小于它隐藏的 implementation，并能通过同一 seam 验证；不为只有一个 adapter 的假设建立公开扩展点。
- 代表性 JS 模块和 TSX happy path 保留在项目测试预算内；边界、故障注入和兼容性场景用临时验证覆盖。
- Rust 1.97、Oxc 0.156、无 JSON 中间树、arena 所有权、Node-API scoped handle 和发布归档约束均通过最终验收。

## 原始要求与标识符

| 标识符 | 用户要求的含义 | 负责任务 |
| --- | --- | --- |
| A1 | 以 implement-direct-estree 为蓝本，输入只限 Oxc 生成的 ESTree Object | T01–T06 |
| A2 | 保持单一公开转换入口和单文件实现的既有外部行为；拆分只改变内部 locality | T01、T06 |
| A3 | 删除任意通用 ESTree 实现，不经过 JSON/Serde/整树镜像 | T02、T03、T06 |
| A4 | 保留 source、UTF-16 span、comments、hashbang、directives、raw 和 arena 语义 | T02、T06 |
| A5 | 覆盖 JS、JSX、TS、TSX、声明文件和 CommonJS 的 Oxc 结果 | T04、T05、T06 |
| A6 | 让代码更易测试、维护和由 AI 导航；拆分必须带来 depth、leverage、locality | T01–T06 |

## 硬约束与明确不做

- 产品外部 seam 仍是同步 `from_estree`；`Program<'a>` 只在调用方提供的 arena 生命周期内使用。
- 只针对 Oxc `0.156.0` 默认 `parseSync(...).program`、同次 parse 的 `comments` 和可选原始 sourceText；不扩展到 Acorn、Babel、任意标准 ESTree、raw/lazy transfer 或浏览器 WASM。
- 不把动态 Node-API 对象先转成 serde/json 或拥有型 Rust ESTree 树；内部 module 可以共享 private context，但不把它提升为新的公开 interface。
- 当前只有一个已证实的 Node-API adapter。除非未来出现第二个真实 adapter，否则不创建可插拔 runtime seam。
- 拆分不是机械地把函数搬到多个文件；每个 work package 必须通过 deletion test 证明复杂度被集中，而不是移动。

## 已验证当前状态

- 最近主体提交为 `7b88f06 feat: add Oxc ESTree object conversion`；它一次性把转换器加入 `src/lib.rs`，约 8.5k 行。
- `src/lib.rs` 目前同时承载入口编排、source/position/comment、N-API 读取、语句模块、表达式和字面量、JSX、TS 与低层构造 helper。
- 既有 from-estree 计划已经预想 `src/input`、`src/source`、`src/convert`、`src/generated` 的责任，但这些目前不是实际 module；本计划把它们当作待验证的候选方向，不直接照搬。
- 根目录没有 `GLOSSARY.md`，也没有 `docs/adr/`；稳定术语继续引用既有 from-estree 计划的术语增量，新的架构术语使用 codebase-design 的 module/interface/depth/seam/adapter/leverage/locality。

## 路线与依赖

```text
T01 基线与候选决策
 ├── T02 source / position / comment module
 ├── T03 N-API input / validation module
 └── T04 expression / literal module（依赖 T02、T03 的 seam）
       └── T05 TS / JSX language modules（可并行设计，实施依赖 T04）
             └── T06 集成、归档与最终验收
```

T02、T03、T05 可以在分析和设计阶段并行；实现阶段按 T02 → T03 → T04 → T05 收敛，避免共享 Context 反复重写。用户选择的首个候选决定第一条实现轨道；其余任务仍保留在完整交付路线中。

## 候选选择与未决事项

架构评审报告提供四个候选：

1. **source / position / comment module（Strong，推荐）**：影响所有语法族，真实 source seam 已存在，deletion test 最清楚。
2. **N-API input / validation module（Worth exploring）**：可集中 ValueType、路径、数组、预算和 cycle 规则，但当前只有一个 Node-API adapter。
3. **expression / literal module（Strong）**：depth 和 leverage 高，但互递归最密集，必须先有 source 与 input seam。
4. **TS / JSX language modules（Worth exploring）**：可提升方言 locality，但若过早拆分会产生多个 shallow module。

当前未决的唯一重大选择是：用户先探索哪一个候选。推荐 1；用户选择后，继续使用 grilling 明确该候选的 interface、private seam、保留测试和迁移顺序。这个选择不会删掉其他要求，只会改变实现次序。

## 设计与任务导航

- 先读[设计索引](design/README.md)，再读[架构现状与拆分顺序](design/architecture.md)和[决策记录](design/decisions.md)。
- 选定候选后按任务依赖阅读：[T01](tasks/01-baseline-and-choice.md) → [T02](tasks/02-source-position-comments.md) → [T03](tasks/03-input-validation.md) → [T04](tasks/04-expression-literals.md) → [T05](tasks/05-typescript-jsx.md) → [T06](tasks/06-integration-and-acceptance.md)。
- 最终检查以[总体验收](acceptance.md)为准；既有 Oxc 输入/输出契约继续以 `docs/plans/from-estree/design/contracts.md` 为权威。

## 测试阶段与预算

受影响代码按 unstable 处理。保留自动化测试只覆盖公开 Oxc object seam 的代表性 JS 模块和 TSX happy path，优先控制在有效测试代码占比 15% 以内，绝不超过 30%。完整验收仍覆盖错误、边界、资源上限、注释、位置、语义和发布归档；超出保留范围的检查使用临时 Node-API harness、故障注入或直接命令验证，验证后移除临时材料。

## 当前报告

带 before/after 图示的临时 HTML 报告由本轮架构评审写入系统临时目录；它是候选选择材料，不是仓库内的第二份权威计划。
