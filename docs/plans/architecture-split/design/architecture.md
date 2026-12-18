# 架构现状与拆分顺序

## 当前 module 形态

当前只有一个实际 Rust module：`src/lib.rs`。它的公开 interface 很小（`from_estree`、`Options`），因此外部 depth 尚可；但 implementation 内部没有清晰 private seam，导致维护者需要在同一文件中追踪多个递归族和共享状态。问题不是文件太长本身，而是职责之间的知识泄漏。

主要职责簇和证据：

| 概念职责 | 代码位置 | 当前泄漏 |
| --- | --- | --- |
| 入口与根编排 | `from_estree`、约 119–234 | 直接创建并驱动所有 shared Context 状态 |
| source / position / comment | `read_hashbang`、`read_span`、`Positions`、约 236–462；`read_comments`/trivia 约 7630–7936 | source slice、UTF-16 map、comment attachment 被多类 reader 直接感知 |
| N-API input / validation | `read_required_string` 约 66–80、`Context` 约 282–354、`cast_object` 约 6241 起，以及全文件动态字段读取 | ValueType、path、budget、cycle 和 Env 规则重复进入语法 reader |
| statement / module | 约 463–1942 | 语句角色和模块属性与根编排、source 恢复耦合 |
| JSX | 约 1943–2531 | JSX 角色和嵌套 expression 共享 Context，但责任没有聚合 |
| TS | 约 4246–5650、8181–8344 | 类型递归、TS module/declaration 和 expression 互相穿插 |
| expression / literal | 约 5651–7620、7997–8158 | target slot、operator、raw、BigInt、RegExp 和 child recursion 形成最大互递归簇 |

## 选择 deep module 的标准

- **Deletion test**：删除候选 module 后，复杂度应集中回到一个明确的调用点；若只是把同样的字段传递复制到多个文件，则不拆。
- **Interface is the test surface**：保留测试通过 Oxc object seam 或候选 module 的稳定 private seam，不测试搬文件后的内部函数列表。
- **Two adapters rule**：只有一个 Node-API adapter 时，input module 先是内部 seam；不为了未来支持 WASM 提前公开第二个 interface。
- **Depth**：候选必须隐藏比 caller 需要了解的更多规则；source 与 expression 满足，单独的 Program 编排 module 目前不满足。
- **Locality / leverage**：修复 source 或 literal 规则时，应该一次修改影响所有调用点，并能通过较小的 seam 验证。

## 推荐实施顺序

### 阶段 0：基线和选择

先记录当前 from_estree 入口、Oxc 版本、公开行为、有效测试代码比例和临时 harness 方式。把四个候选的依赖图与风险写入决策记录。用户选择首个候选后，才为该候选设计具体 interface。

### 阶段 1：source / position / comment

先收拢 UTF-16→UTF-8 map、span/range 验证、source slice、hashbang、comments、trivia 和 raw source authority。目标是让其他 conversion module 只消费已验证的位置信息，不自行切片或解释注释。必须保持无 source 的空 span、孤立代理项、CRLF、hashbang 去重和纯注释语义。

### 阶段 2：N-API input / validation

把动态句柄读取、ValueType 检查、required/optional/null、数组 hole、pathful error、budget 和 active cycle tracking 收拢。它不生成通用输入树，不跨 callback 保存 handle。由于只有一个 adapter，module 只做内部 seam；真实 Node-API harness 是主要测试 adapter。

### 阶段 3：expression / literal

在 source 和 input seam 稳定后，把 expression dispatch、assignment target、operator、member、array/object、template、numeric、BigInt、RegExp、raw spelling 和 child recursion 聚合。父级只表达目标槽位和调用意图；literal 和 target 规则隐藏在 implementation 内。

### 阶段 4：TS / JSX language modules

最后按真实递归族收拢 JSX 与 TS。JSX 需要保留 Oxc 对 `JSXIdentifier` 的 intrinsic/reference/this 角色恢复；TS 需要保留 TS module、type literal、type parameter、declaration 和 expression interop。若拆分后 caller 仍传递完整 Context 细节，说明 module 仍 shallow，应退回调整 seam。

### 阶段 5：集成与回收

保持 `src/lib.rs` 的公开入口作为薄的 orchestration module，移除重复 helper、死分支和临时 adapter。用同一 Node-API harness 运行 semantic/codegen/reparse，确认发布归档只包含所需源码和文档。若某个候选没有形成真实 depth，停止拆分并保留在当前 module。

## 不建议单列的候选

Program/statement orchestration 目前已经是相对有 depth 的入口编排；单独搬成 `program.rs` 可能只是文件搬运。应在阶段 5 依据实际调用图再决定，而不是作为首批 work package。
