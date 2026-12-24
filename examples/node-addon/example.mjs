import { createRequire } from "node:module";
import { parseSync } from "oxc-parser";

const require = createRequire(import.meta.url);
const addon = require("./oxc_from_estree_example.node");
const sourceText = "export const answer = 42;";
const { program, comments, errors } = parseSync("example.mjs", sourceText);

if (errors.length > 0) {
  throw new Error(errors[0].message);
}

console.log(addon.generate(program, comments, sourceText));
