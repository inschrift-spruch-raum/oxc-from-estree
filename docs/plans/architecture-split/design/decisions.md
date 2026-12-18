# 决策与未决选择

## D1：先做 source / position / comment（推荐，待用户选择）

- **状态**：推荐，等待用户从四个候选中选择。
- **依据**：它被入口、literal、module、comments 和 trivia 同时使用；删除后复杂度会扩散到几十个 reader，deletion test 为真。
- **影响**：若用户选择其他候选，T01 仍先建立基线，后续任务只改变顺序；A1–A6 不被缩减。

## D2：保留单一外部 seam

- `from_estree` 继续是调用方使用的唯一转换 interface；内部拆分不能要求调用方知道新 module。
- `Options`、arena 生命周期、同步 Node-API handles 和 Oxc-only 输入仍由既有 from-estree 契约定义。
- 这是兼容性决策，不是为每个内部 module 复制公开入口。

## D3：先做内部 seam，不提前抽象第二个 adapter

当前实证只有 Node-API adapter。纯 Rust fake、浏览器/WASM runtime 和其他 ESTree producer 都没有被用户要求，也没有第二个真实 adapter。因此 input module 的 seam 先保持 private；只有出现第二个 adapter 或明确需求，才重新评估公开 interface。

## D4：按依赖顺序拆，不按文件大小拆

source/position 规则决定 raw 和 span；input 规则决定动态句柄和错误；expression 依赖前两者；TS/JSX 又依赖 expression。把 TS/JSX 先搬出去会产生 shallow module，把 Program 单独搬出去会重复 Context 传递，所以采用 T02 → T03 → T04 → T05 的实现顺序。

## D5：测试代码预算遵循 unstable policy

保留测试只占代表性 Oxc object happy paths；错误、边界和故障注入仍是验收要求，但使用临时 harness/直接检查。总有效测试代码优先不超过 15%，绝不超过 30%。不以移动测试文件或压缩代码规避预算。

## 需要用户选择的事项

用户只需要选择首先探索的候选：source/position/comment、N-API input/validation、expression/literal 或 TS/JSX。选择后再通过 grilling 确认具体 interface、private seam、替换顺序和哪些旧测试删除；在此之前本计划不把候选 interface 当作既定事实。
