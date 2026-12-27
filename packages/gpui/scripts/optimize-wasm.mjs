import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { brotliCompressSync, constants, gzipSync } from "node:zlib";

const [, , file, dir] = process.argv;
const optimizer = "node_modules/binaryen/bin/wasm-opt";
const flags = ["-Oz"];
// Both production editions use the same wasm-bindgen output.
const input = readFileSync(file);
const key = createHash("sha256")
  .update(input)
  .update(readFileSync(optimizer))
  .update(JSON.stringify(flags))
  .digest("hex");
const cache = join(dir, "optimized.wasm");
const stamp = join(dir, "optimized.sha256");
if (!existsSync(cache) || !existsSync(stamp) || readFileSync(stamp, "utf8") !== key) {
  const temp = cache + "." + process.pid;
  execFileSync(process.execPath, [optimizer, ...flags, file, "-o", temp], { stdio: "inherit" });
  if (!WebAssembly.validate(readFileSync(temp))) throw Error("Invalid optimized Wasm");
  renameSync(temp, cache);
  writeFileSync(stamp, key);
}
const wasm = readFileSync(cache);
writeFileSync(file, wasm);
const gzip = gzipSync(wasm, { level: 9 });
const br = brotliCompressSync(wasm, { params: { [constants.BROTLI_PARAM_QUALITY]: 6 } });
console.log(
  `Wasm bytes: ${input.length} -> ${wasm.length}, gzip: ${gzip.length}, Brotli: ${br.length}`,
);
