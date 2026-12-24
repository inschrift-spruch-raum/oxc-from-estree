# Node.js addon example

This standalone example parses JavaScript with `oxc-parser` 0.156.0, passes the
resulting Oxc `Program` object to `oxc-from-estree` through napi-rs, and prints
code generated from the resulting Oxc AST.

From this directory, run: `npm ci`, `npm run build`, then `npm start`.
The build script compiles the Rust addon and copies the platform library to
`oxc_from_estree_example.node`, which Node loads from `example.mjs`.
