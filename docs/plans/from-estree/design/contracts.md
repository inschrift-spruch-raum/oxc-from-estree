# 调用与诊断契约

## Rust 边界（拟定）

概念签名：`from_estree<'js, 'a>(env: &Env, program: Object<'js>, comments: Option<Array<'js>>, source_text: Option<Utf16String>, arena: &'a Allocator, options: &Options) -> napi::Result<Program<'a>>`。具体 scoped `Object`/`Unknown`/`Array` 类型按 W1 锁定的 napi-rs v3 API 定稿。首参限定为匹配版本 Oxc `oxc-parser` 公共 `parseSync(filename, sourceText, options).program` 默认路径生成的对象，不接受其他 ESTree 生产者；W1 锁定 Oxc crate、npm parser 和解析选项。该次 parse 调用返回的 `comments` 与传入的原始 sourceText 可作为两个可选值直接传入，不包成 JSON envelope。Oxc wrapper 自行把结果材料化为 JS object 的步骤属于生产者；本转换器直接通过 Node-API 读取已生成对象的字段和数组元素，立即建立 Oxc 节点，不执行 stringify/JSON.parse，不经 serde JSON 中间值或完整 Rust 镜像。JS 句柄仅用于同步 N-API callback，绝不保存进 AST、arena、异步任务或线程。Node-API 回调参数不能脱离 callback 构造；调用方以同步 `#[napi]` callback 提供 scoped handles，调用 Rust `from_estree` 函数并在同一 callback 中使用返回的 AST。test-only native addon 验证真实 Oxc 输出对象；产品转换 API 不把 AST 转成 JS 对象。标识符、集合和节点字符串按目标字段复制/分配到 `arena`；source_text 若提供则读 UTF-16 并转换/复制为 Oxc `Program.source_text` 所需的 Rust UTF-8 `&str`。Rust 调用方持有 arena 直到 AST 最后一次使用。Oxc 输出 `BigIntLiteral` 的 `bigint: string` 是 Oxc decimal value 的权威来源，完整保留任意精度；不依赖 Node-API BigInt words feature，也不通过 JS `value` 窄化。缺失或格式非法时报字段路径错误，不以 raw/sourceText 猜测恢复。RegExp 节点以 Oxc 输出的 `regex.pattern/flags` 为权威结构数据，`value` 是否为原生 RegExp 不影响转换。

只支持 W1 锁定版本的 Oxc `parseSync(...).program` 默认输出对象及 W1 记录的解析选项；不对其他 ESTree 生产者、独立 ESTree 标准全量兼容或 `experimentalRawTransfer`/`experimentalLazy` 输出作承诺。覆盖该输出实际可达的 JS、JSX、TS、TSX 和声明文件节点。调用方按解析时的设置提供 JS、JSX、TS、TSX 或声明模式；根 `sourceType` 只表示 script、module 或 commonjs，和显式模块设置冲突时报告错误。所选 Oxc 输出中必需字段缺失、类型不符或出现未登记节点时给出路径诊断。只读取映射清单声明的字段，忽略非结构元数据。逐字段读取时保留缺失、undefined、null 与实际类型的区别。

## JavaScript 对象入口（Node-API）

调用方通过 napi-rs 把上述 Oxc 生成的 Program `Object` 作为首参传进 Rust；同一次 parse 调用的 `comments` Array 与原始 sourceText UTF-16 string 若提供，分别通过独立可选参数传入。转换器用 scoped N-API handles 直接读取锁定输出 schema 的字段和数组元素，并直接构造 Oxc 节点。不得添加本 crate 自己的 `encodeEstree`、JSON 字符串参数、serde_json 或完整输入树镜像；Oxc 生产者如何生成其对象不属于本 crate 的输入路径。只访问需要的属性且每个属性只读取一次。BigInt 使用 Oxc 输出 `bigint` decimal string 转换为 Oxc `Str`；它是权威字段，不读取或窄化原生 BigInt `value`。正则以 Oxc 输出 `regex.pattern/flags` 为结构来源，不依赖 `value` 类型或实例检查；JS 字符串以 `Utf16String` 码元读取，用 Oxc `JSStrBuilder::push_utf16` 写入 arena，保留 literal value 中的 lone surrogate。缺失、undefined、null 与值按锁定输出字段规则区别。Oxc 输出的 `ArrayExpression.elements` / `ArrayPattern.elements` 用 null 表示 elision 并映射为 Oxc 的 None；其它必需数组中的 null 按字段类型报错。通过 `Array.has_element` 识别被测试故障注入的 sparse hole，并将其作为损坏输入报告。

Node-API 函数必须同步。调用方先从 Oxc 解析结果取得 `program`，不把整个 ParseResult、Proxy 或自定义 getter 树传入。转换器校验锁定版本的字段形状，无需鉴别对象来源。允许调用前编辑 Oxc 对象中符合该形状的字段；调用期间对象须保持稳定。只沿映射清单的结构字段递归，忽略 `parent` 等非结构字段，并保留深度、节点数和数组长度预算。

N-API 句柄只能在调用回调中读取，不能保存进 `Program` 或跨线程。此转换函数把 `Program<'a>` 返回给 Rust 调用方；JS 传入对象，但 Rust AST 不跨 FFI 变成普通 JS 对象。Rust 调用方在有效 arena 生命周期内使用结果。若以后要求 JS 跨 callback 长期持有 AST，须另行增加拥有 arena 与 AST 的安全 native handle。

基于 Node-API 的逐字段访问有每个属性的 N-API 调用开销；W8 用锁定版本 Oxc parser 实际生成的 AST 对象基准评估，按 schema 仅读取必要字段并缓存本次读取的值。

## 来源与位置

锁定版本 Oxc 的 ESTree 对象用 UTF-16 码元偏移表示位置。`start`/`end` 为必需字段；启用 `range` 时附带同一单位的 `[start, end]`，两者须一致。`loc` 不能替代它们。有原始 `sourceText` 时，一次扫描建立 UTF-16→UTF-8 字节映射，用于 Rust AST 的 span 和源码切片；检查整数类型、u32 溢出、倒置、越界及代理对内部偏移。`Program.source_text` 是 Rust `&str`，原始源码含孤立代理项时返回错误；节点值中的孤立代理项仍用 `JSStrBuilder::push_utf16` 保留。

省略 `sourceText` 时，仍验证 `start`/`end` 与可选 `range` 的形状和一致性。输出使用空的 `source_text` 和空字节 span（`0..0`），保留可用的 `raw` 并禁用源码切片；不能把 UTF-16 偏移当作字节偏移。需要原文或真实字节位置时，须传入原始源码。缺失必需位置字段仍是输入错误。

注释从同一次 Oxc parse 调用返回的独立 `comments: Array` 参数直接读取，按锁定版本输出的 Comment 字段映射；不兼容其他注释生产者的扩展形状。校验 Line/Block 的分隔符、范围和原文，排序并按目标版本补充附着位置、换行和纯注释标记。hashbang 单独建节点并去掉同范围伪注释。无源码且有依赖切片的注释时要求提供原文，不能偷偷丢弃。

## 失败行为

错误含类别、字段路径（如 `$.body[0].declarations[0].id`）、期望角色、实际 JS ValueType 及可用位置。区分 N-API 访问异常、所选 Oxc 输出缺字段、null/type 冲突、非法槽位、方言、源码不足和资源上限；N-API 访问异常必须向调用方传播。直接递归读取期间检查深度、节点数和输入数组长度限制，W2 用真实 Oxc 输出和故障注入样例实测制定并公布默认值。对非 Oxc 对象不作兼容承诺。禁止 panic、截断、返回半棵树或重置调用者共享 arena。失败留下的分配随 arena 回收，批量调用可按文件使用独立 arena。
