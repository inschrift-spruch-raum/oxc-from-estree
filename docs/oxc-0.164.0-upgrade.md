# Oxc 0.164.0 升级记录

> 变更日期：2026-12-25。本文是本次依赖升级的独立记录；`docs/plans/` 下既有计划文档保持不变。

## 升级范围

仓库原先统一使用 Oxc 0.156.0。本次将根 crate、`examples/node-addon` 和 `examples/wasm` 使用的 Oxc Rust crates、Node parser 及 WASI binding 统一升级到 0.164.0。直接依赖使用精确版本锁定，Cargo.lock 和两个示例的 package-lock.json 同步更新。

| 位置 | 升级内容 |
| --- | --- |
| 根 crate | `oxc_allocator`、`oxc_ast`、`oxc_span`、`oxc_str`、`oxc_syntax` = 0.164.0 |
| Node addon | `oxc-parser`、`oxc_allocator`、`oxc_codegen` = 0.164.0 |
| 浏览器 WASM | `oxc-parser`、`@oxc-parser/binding-wasm32-wasip1`、`oxc_allocator`、`oxc_codegen` = 0.164.0 |
| 工具链 | Oxc 0.164.0 crates 的最低 Rust 版本为 1.98，因此根 crate 和两个独立示例声明 `rust-version = "1.98"` |

## 源码适配

- 使用 `AstBuilder::new_fresh` 建立 arena-backed `NodeIdCounter`，让 `Program` 使用 root NodeId 并保存后续计数器；`Comment::new` 保留未归属的可选 node id。
- 移除 0.160 删除的 `NumberBase`、`BigintBase` 以及 literal AST 的 `base` 参数；仍校验 ESTree 的 `raw` 与数值或十进制 BigInt 一致。
- 按 0.161 的 AST 结构，将对象方法、getter、setter 转换为 `ObjectMethodProperty`，普通 `init` 属性转换为 `ObjectProperty`。
- 按 0.162 的结构，将数组模式和数组赋值目标的 `null` 空位转换为显式 `Elision`，普通元素转换为对应的 element enum。
- 适配 0.164 中 BindingProperty、AssignmentTargetProperty、类成员、TypeScript 签名和外部模块 attributes 的构造器字段变化。

## WASM 与 npm 依赖说明

0.164.0 的 parser browser export 仍使用 `src-js/wasm.js`，WASI target 仍为 `wasm32-wasip1`；示例继续使用普通 `parseSync`，不使用 WASM 不支持的 `experimentalRawTransfer`。

官方 `@oxc-parser/binding-wasm32-wasip1@0.164.0` 依赖 `@emnapi/core` 和 `@emnapi/runtime` 2.0.0-alpha.6，以及 `@napi-rs/wasm-runtime` 1.3.x。当前 registry 元数据中，后者的 peer 范围不包含 alpha.6，因此 `npm ci` 会报告 peer dependency warning；它在本机安装阶段未导致失败。该发布元数据现状记录于 [binding registry](https://registry.npmjs.org/@oxc-parser%2fbinding-wasm32-wasip1/0.164.0) 和 [wasm-runtime registry](https://registry.npmjs.org/@napi-rs/wasm-runtime/1.3.1)。

## 验证记录

- [x] `npm ci --no-audit --no-fund`：`examples/node-addon` 和 `examples/wasm` 均完成；WASM 示例显示上述 peer warning。
- [x] 根 crate：`cargo fmt --check`、`cargo check --locked` 和 `cargo test --locked` 均通过；仅有项目原有的 homepage/repository 重复警告。
- [x] Node addon：在 `examples/node-addon` 运行 `npm run build && npm start`，输出 `export const answer = 42;`。脚本 `build.mjs` 和 `example.mjs` 的 `node --check` 也通过。
- [x] WASM：在 `examples/wasm` 运行 `npm run build:wasm && npm run build`，napi release 构建和 Vite production bundle 均通过。直接裸跑 `cargo check --target wasm32-wasip1` 仍需要 `EMNAPI_LINK_DIR`；项目推荐的 napi 脚本会正确设置它。
- [x] `cargo package --allow-dirty --locked --offline` 自校验通过，`git diff --check` 通过，并确认 `docs/plans/` 没有本次变更。

## 明确不在本次范围内

不改写或回填既有 `docs/plans/from-estree/`、`docs/plans/architecture-split/` 计划中的历史版本基线；如需解释旧计划与当前实现的差异，以本文为升级后的补充记录。也不提交或发布仓库。
