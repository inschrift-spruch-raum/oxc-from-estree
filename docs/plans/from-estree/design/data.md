# 逆向映射规则

以[术语](glossary.md)中的目标槽位分派。输入字段清单只针对 W1 锁定版本 Oxc `parseSync(...).program` 默认输出 profile，覆盖该输出实际可达的联合类型；不把其他 ESTree 生产者的字段变化作为兼容要求。先解析父字段要求的联合类型，再按 type、判别字段和语言模式选择具体构造器。每行清单标明输入字段、缺失与 null 的区别、默认值来源、目标字段、负责工作包和验证样例。正向 `skip` 只说明信息缺失，不能自动推出默认值。

|类别|恢复规则与检查|
|---|---|
|标识符|`const x = obj.x + x` 三个 x 依次为 BindingIdentifier、IdentifierName、IdentifierReference。标签、私有名、JSX 名字分别进入专用类型。赋值目标按读写上下文构造，不能把所有左侧当声明。|
|成员与运算|`computed`、私有属性与 optional 决定成员变体，保留 ChainExpression 边界与括号。区分 `#x in obj`、普通 in、逻辑与二元运算，校验运算符和操作数类型。|
|字面量|按 Oxc 输出的 JS ValueType 判别 String、Number、Boolean、null；BigInt 使用 Oxc 输出必需的 `bigint` decimal string，不依赖原生 BigInt `value`；正则使用 Oxc 输出的 `regex.pattern/flags` 元数据而非 RegExp 实例。按实际输出字段读取 `raw`。恢复数值进制、指数、分隔符、任意精度 BigInt 十进制数字、模板 raw/cooked 和 UTF-16 JS 字符串。使用 Oxc JSStrBuilder 保留 Literal.value 的 lone surrogate。Oxc 输出的 ArrayExpression/ArrayPattern elision 以 null 表示并映射为 None；其它必需数组中的 null 按字段类型报错，测试注入的 sparse hole 视为损坏输入。直接句柄读取见[接口](contracts.md)。|
|模式与属性|按表达式、声明、形参、赋值分流 Object/ArrayPattern、Property 和 AssignmentPattern。拆出尾部 rest，保留默认值、空位、简写和计算键。把声明 kind 传给 declarator。|
|函数与作用域|区分声明、表达式、方法和箭头，拆出形参及 rest。表达式箭头按目标版内部 FunctionBody 约定包装并设置 expression。只在 Program 和函数体取连续指令前缀，有 directive 时核对字符串，缺标记时结合括号和源码判断。普通块不提取。|
|类与模块|按父节点区分匿名默认导出、普通声明、访问器、字段和静态块。恢复 import/export 的 local、imported、exported、source、attributes 和 type/value 模式，检查仅模块允许的形式。|
|JSX 与 TS|JSX 文本、命名空间、成员和容器分别构建。对照选定版手写转换器把扁平化的装饰器、可选标志、类型注解、this 参数、参数属性还给实际拥有者。保留声明、类型参数、签名、枚举、命名空间、类型断言和 TSX 消歧信息。|

转换器直接读取 JS 对象中属于所选 Oxc schema 的字段，不枚举可选 `parent` 等辅助字段，也不克隆完整输入树。原始源码只用于 UTF-16 偏移映射、词法拼写和源码切片。输入树中的 name、value、operator 和子节点优先。Oxc 输出 `start`/`end` 必须存在；可选 `range` 存在时必须与它们一致。显式 raw 与值冲突时给出字段错误，源码切片与修改后的值不一致时不用旧切片生成 raw。缺失可选 raw 用构造器允许的空值或规范拼写。遇到歧义且会改变语义时报告输入错误。源码无法证明的纯函数标记等优化提示按保守值处理。

节点、引用、符号、作用域编号使用选定版构造器的初始状态，忽略输入中的分析缓存。对照 parser 产物核实节点计数和 semantic 所需前置条件，按需调用官方初始化接口。不得伪造已解析的关联。
