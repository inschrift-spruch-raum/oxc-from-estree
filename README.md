# oxc-from-estree

将 `oxc-parser` 0.156.0 生成的 ESTree `Program` 对象转换为同版 Rust Oxc AST。Rust 同步读取 Node-API 对象句柄，直接在调用方的 arena 中构造 `oxc_ast::ast::Program`。转换器集中在 [`src/lib.rs`](src/lib.rs)。

## Node.js 示例

[`examples/node-addon`](examples/node-addon) 是一个完整的 napi-rs addon。它用 `oxc-parser` 解析源码，把同一次解析产生的 `program`、`comments` 和原始 `sourceText` 传给 `from_estree`，再用 `oxc_codegen` 输出代码。

在仓库根目录运行：

```sh
cd examples/node-addon
npm ci
npm run build
npm start
```

输出应为 `export const answer = 42;`。完整的可运行工程在仓库的 [`examples/node-addon`](examples/node-addon) 中。

N-API addon 的 Rust 入口：

```rust
use napi::{Env, bindgen_prelude::{Array, Object, Result, Utf16String}};
use napi_derive::napi;
use oxc_allocator::Allocator;
use oxc_codegen::Codegen;
use oxc_from_estree::{Options, from_estree};

#[napi(js_name = "generate")]
pub fn generate(
    env: Env, program: Object, comments: Option<Array>, source_text: Option<Utf16String>,
) -> Result<String> {
    let arena = Allocator::default();
    let ast = from_estree(
        &env, program, comments, source_text, &arena, &Options::default(),
    )?;
    Ok(Codegen::new().build(&ast).code)
}
```

Node.js 调用端：

```js
import { createRequire } from "node:module";
import { parseSync } from "oxc-parser";

const require = createRequire(import.meta.url);
const addon = require("./oxc_from_estree_example.node");
const sourceText = "export const answer = 42;";
const { program, comments, errors } = parseSync("example.mjs", sourceText);
if (errors.length > 0) throw new Error(errors[0].message);
console.log(addon.generate(program, comments, sourceText));
```

`oxc-parser`、`oxc_allocator`、`oxc_ast` 和 `oxc_codegen` 应使用匹配的 Oxc 版本。示例使用 Oxc 0.156.0。

## 输入契约

- 输入以 Oxc 0.156.0 公共解析器默认路径生成的对象字段为准。JS 对象只在同步调用中读取，返回的 AST 借用 Rust arena。
- `Options::source_type` 提供原来的 JS、JSX、TS、TSX 或声明文件标志。默认 JS 模式从根节点 `sourceType` 取模块类型。其他语言可用 `SourceType::tsx().with_unambiguous(true)` 等组合。传入显式模块类型时，须与根节点一致。
- 节点位置使用 UTF-16 `start` 和 `end`。若启用了 `range`，两个位置字段须与它一致。提供原始 `sourceText` 时转换为 UTF-8 字节 span，省略源码时使用空 span。普通注释需要源码，hashbang 从 `Program.hashbang` 读取。
- 大整数使用 Oxc 的十进制 `bigint` 字段，正则表达式使用 `regex.pattern` 和 `regex.flags`。字符串字面量保留孤立代理项。
- 无效字段返回 `napi::Error` 并指出字段或对象路径。`Options` 默认限制递归深度为 512、节点数为 1,000,000。最低 Rust 版本为 1.97，napi-rs 版本为 3.17.0。`oxc-parser` 0.156.0 支持 Node.js 20.19 以上的 20.x 和 22.12 以上的版本。
