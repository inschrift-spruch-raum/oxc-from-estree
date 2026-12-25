# oxc-from-estree

将 `oxc-parser` 0.164.0 生成的 ESTree `Program` 对象转换为同版 Rust Oxc AST。Rust 同步读取 Node-API 对象句柄，直接在调用方的 arena 中构造 `oxc_ast::ast::Program`。转换器集中在 [`src/lib.rs`](src/lib.rs)。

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

`oxc-parser`、`oxc_allocator`、`oxc_ast` 和 `oxc_codegen` 应使用匹配的 Oxc 版本。示例使用 Oxc 0.164.0。

## 浏览器 WASM 示例

[`examples/wasm`](examples/wasm) 是独立的浏览器示例，演示完整的 `oxc-parser` → `oxc-from-estree` → `oxc_codegen` 流程：官方 parser WASM 生成 ESTree `Program`，然后由 napi-rs 编译成 `wasm32-wasip1` 的转换器通过 emnapi 在浏览器调用。两个模块直接传递 JS AST 对象。

从仓库根目录运行：

```sh
cd examples/wasm
rustup target add wasm32-wasip1
npm ci
npm run build:wasm
npm run dev
```

打开 `http://127.0.0.1:4173`，编辑 JavaScript 后点“解析并转换”。如修改了 `vite.config.js`，先停止并重启 `npm run dev`，让 Vite 重新读取配置。示例会把 WASI 初始化错误显示在页面中。

要生成静态浏览器 bundle，在 `examples/wasm` 目录运行 `npm run build`；文件会生成到 `examples/wasm/dist`。

浏览器示例使用普通 `parseSync`；`experimentalRawTransfer` 不支持浏览器环境。

## 输入契约

- 输入以 Oxc 0.164.0 公共解析器默认路径生成的对象字段为准。JS 对象只在同步调用中读取，返回的 AST 借用 Rust arena。
- `Options::source_type` 提供原来的 JS、JSX、TS、TSX 或声明文件标志。默认 JS 模式从根节点 `sourceType` 取模块类型。其他语言可用 `SourceType::tsx().with_unambiguous(true)` 等组合。传入显式模块类型时，须与根节点一致。
- 节点位置使用 UTF-16 `start` 和 `end`。若启用了 `range`，两个位置字段须与它一致。提供原始 `sourceText` 时转换为 UTF-8 字节 span，省略源码时使用空 span。普通注释需要源码，hashbang 从 `Program.hashbang` 读取。
- 大整数使用 Oxc 的十进制 `bigint` 字段，正则表达式使用 `regex.pattern` 和 `regex.flags`。字符串字面量保留孤立代理项。
- 无效字段返回 `napi::Error` 并指出字段或对象路径。`Options` 默认限制递归深度为 512、节点数为 1,000,000。最低 Rust 版本为 1.98，napi-rs 版本为 3.17.0。`oxc-parser` 0.164.0 支持 Node.js 20.19 以上的 20.x 和 22.12 以上的版本。
