# T01 基线与候选选择

**覆盖要求**：A1–A6 作为全计划基线。

## 交付物

- 记录 `src/lib.rs` 的职责簇、函数调用方向、共享 Context 字段和 Oxc 输入/输出不变量。
- 用当前 Node-API harness 取得一个 JS module 和一个 TSX 代表性 happy path，保存可比较的 semantic/codegen/reparse 基线；其余边界仍使用临时样例。
- 计算当前有效测试代码占比，声明 unstable 阶段的保留范围。
- 让用户在四个候选中选择第一个深模块；把选择和影响写入 [decisions.md](../design/decisions.md)。

## 依赖与设计链接

- 无实现依赖；阅读 [architecture](../design/architecture.md)、[decisions](../design/decisions.md) 和既有 [contracts](../../from-estree/design/contracts.md)。
- 不在此任务定义具体新 interface；只冻结外部 seam 和行为基线。

## 局部验收

- 两个代表性输入通过现有语义、代码生成和重解析比较。
- 基线中明确记录 `sourceType`、range、comments、hashbang、arena 和 Node-API handle 的行为。
- 选择结果能决定 T02–T05 的实际实施顺序；若用户暂不选择，后续实现任务暂停，不修改产品代码。

## 保留测试范围与风险

只保留 JS 与 TSX 两个公开 seam happy paths。临时验证可覆盖边界，但不进入 retained suite。主要风险是基线不完整导致后续把行为变化误判成重构；用同版 Oxc parser 和现有独立 shim 降低风险。
