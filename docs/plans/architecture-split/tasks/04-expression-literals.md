# T04 语句、类、表达式与字面量迁移切片

**覆盖要求**：A1、A2、A3、A5、A6。**依赖**：T01、T02、T03；属于同一整体迁移批次，不能单独交付。

## 交付物

- 按 [topology](../design/topology.md) 拆分 program/statements/classes/modules/functions/bindings 与 expressions/literals 的文件责任。
- 收拢 expression dispatch、assignment target、operators、collections、calls、templates、String/Number/BigInt/RegExp raw 规则；父级不重复字段读取和 source 解释。
- 把 `read_expression_object` 和其他长 dispatch 分为按语义闭合的 handlers；任何单文件超过 300 行都视为未完成。
- 保持直接构造 Oxc AST、arena 类型和 TS/JSX child conversion 的 private interop。

## 设计链接与边界

- [topology](../design/topology.md) 的 `convert/statements`、`classes`、`modules`、`expressions`、`literals` 是目标责任；既有 [data](../../from-estree/design/data.md) 是字段映射权威。
- 不按函数一文件；只有能通过 deletion test 的 deep module 才独立成文件，其他 helper 留在所属语法族。
- 不创建第二个 ESTree/runtime adapter，也不把 expression 逻辑重写为源码再解析。

## 局部验收

- JS/TS 对象的 semantic/codegen/reparse 与基线一致；临时检查 BigInt、RegExp、Infinity、raw、template、assignment target、elision、invalid target、对象编辑。
- statement/module/class/function/binding 结果保持 API、scope、directive、import/export attributes 和 CommonJS 语义。
- 代码物理行数扫描对所有迁移文件均 ≤300，推荐≤250。

## 风险

expression、TS literal、JSX expression container 的互递归最容易泄漏 Context；如果新 interface 变成十几个参数的转发层，应回到 T02 重画 private seam，而不是继续拆文件。
