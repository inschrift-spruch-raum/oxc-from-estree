import { spawnSync } from "node:child_process";
import { copyFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import path from "node:path";

const root = path.dirname(fileURLToPath(import.meta.url));
const build = spawnSync("cargo", ["build", "--locked", "--manifest-path", path.join(root, "Cargo.toml")], {
  cwd: root,
  stdio: "inherit",
});

if (build.error) throw build.error;
if (build.status !== 0) process.exit(build.status ?? 1);

const libraryName = "oxc_from_estree_example";
const libraryFile = process.platform === "win32"
  ? `${libraryName}.dll`
  : process.platform === "darwin"
    ? `lib${libraryName}.dylib`
    : `lib${libraryName}.so`;
copyFileSync(
  path.join(root, "target", "debug", libraryFile),
  path.join(root, `${libraryName}.node`),
);
