# Browser WASM example

This standalone example runs the full `oxc-parser` → `oxc-from-estree` → `oxc_codegen` pipeline in a browser:

- `oxc-parser` uses its official `wasm32-wasip1` browser binding to produce an ESTree `Program`.
- This project is compiled to `wasm32-wasip1` by napi-rs. The generated browser loader uses emnapi to expose the existing N-API converter.
- Vite bundles the two WASM modules and serves the page.

The parser, its WASI binding, and the converter's Rust Oxc crates all use Oxc 0.164.0.

## Run

Install the Rust target once, then from this directory run:

```sh
rustup target add wasm32-wasip1
npm ci
npm run build:wasm
npm run dev
```

Open <http://127.0.0.1:4173>. Edit the JavaScript and click **解析并转换**. Build a static site with `npm run build`; Vite writes it to `dist/`.

The first WASI build compiles the Rust dependency graph. `npm ci` installs the Oxc parser WASI binding explicitly because `oxc-parser`’s browser export imports that package. The emnapi packages are pinned together because the N-API CLI requires their versions to match.

This uses ordinary `parseSync`; Oxc parser’s `experimentalRawTransfer` mode is not supported in browsers.
