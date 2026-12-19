# T03 source 与 input 迁移切片

**覆盖要求**：A1、A3、A4、A6。**依赖**：T01、T02；属于同一整体迁移批次，不能单独交付。

## 交付物

- 收拢 UTF-16→UTF-8 position/range/source slice、hashbang、comments、trivia 和 raw authority 到 source 目标文件。
- 收拢 dynamic `Object`/`Unknown`/`Array` 读取、required/optional/null/undefined、ValueType、path、array hole、budget 和 active-cycle 到 input/context 目标文件。
- 保持 scoped Node-API handle 只在同步 callback 使用；不生成通用 ESTree mirror、不跨 callback 保存 handle。
- 保持 `read_statement_inner` 等长函数通过语义 family handler 分散，不产生超过 300 行的新文件。

## 设计链接与边界

- [topology](../design/topology.md) 定义 `src/source/*` 与 `src/input/*` 的责任；既有 [contracts](../../from-estree/design/contracts.md) 定义 source/position/N-API 语义。
- source/input 只提供 private capabilities；不新增公开 Rust interface、Node-API adapter 或 JSON/Serde 路径。

## 局部验收

- 临时 harness 验证 UTF-16/UTF-8、range、无 source、hashbang/comment 去重、CRLF/emoji、孤立代理项和 raw/object authority。
- 缺字段、错误 ValueType、null/undefined、sparse hole、cycle、depth/node budget 和 getter 异常仍保留路径化错误/异常传播。
- 迁移后的整体代码尚未 cutover；本切片结果只在 T06 与其他切片合并后发布。

## 风险

source 与 input 状态过度共享会形成浅 module；若 caller 需要知道完整 Context，按 T02 的 private capability 重新收窄，不绕过 300 行门槛。
