# T02 source / position / comment module

**覆盖要求**：A1、A3、A4、A6。**依赖**：T01；可与 T03/T05 的分析并行，实施前等待候选选择。

## 交付物

- 收拢 UTF-16→UTF-8 position map、`start`/`end`/`range` 验证、byte span、source slice 和源码长度/代理对检查。
- 收拢 Oxc hashbang、comments、comment classification、trivia attachment 和 raw source authority。
- 保持无 source 的空 span、comments 需要 source、hashbang duplicate comment 去重、CRLF/emoji、孤立代理项和修改后 AST 优先级。
- 让表达式、模块和语言族只通过选定的 private seam 获取 position/source facts；不重复实现切片规则。

## 设计链接与实现边界

- 阅读 [架构顺序](../design/architecture.md) 的阶段 1 和既有 [source/position contract](../../from-estree/design/contracts.md)。
- 不创建公开 source adapter；当前只有一个 in-process source representation。
- 不把 comment AST 转成通用中间树；返回目标 Oxc comment/metadata 所需的 arena 值。

## 局部验收

- 通过临时 Oxc object 直接检查 UTF-16/UTF-8、range、无源码、hashbang 和 comments。
- 代表性 JS 与 TSX retained tests 的生成代码和 semantic 结果不变。
- 受控修改 node value 后 raw/source 不错误复用旧切片。

## 风险

comment attachment 和 pure/no-side-effects trivia 最容易发生隐性变化。若新 seam 需要 caller 传递完整 Context，停止搬运并回到设计；这意味着 module 还不够 deep。
