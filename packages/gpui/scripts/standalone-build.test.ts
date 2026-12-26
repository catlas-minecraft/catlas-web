import assert from "node:assert/strict";
import {
  realpathSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { resolve } from "node:path";
import test from "node:test";
import { build } from "vite-plus";
import { standaloneData } from "./standalone-build.ts";

await test("Standalone rebuilds public data without changing the originals", async (t) => {
  const base = mkdtempSync(resolve(realpathSync(tmpdir()), "catlas-"));
  t.after(() => rmSync(base, { recursive: true, force: true }));
  const output = resolve(base, "dist-standalone");
  const file = resolve(base, "standalone.config.json");
  const config = (worlds: unknown[]) => writeFileSync(file, JSON.stringify({ worlds }));
  const run = () =>
    build({
      root: base,
      configFile: false,
      logLevel: "silent",
      plugins: [standaloneData(base)],
      build: { outDir: output, emptyOutDir: true },
    });
  writeFileSync(resolve(base, "index.html"), "Catlas");
  const list = () => JSON.parse(readFileSync(resolve(output, "worlds.json"), "utf8"));
  await run();
  assert.deepEqual(list(), []);
  const local = { slug: "one", name: "One", tileDir: "data" };
  const remote = { slug: "two", name: "Two", configUrl: "https://example.com/world.json" };
  config([local, remote]);
  await assert.rejects(run(), /ENOENT/);
  mkdirSync(resolve(base, "data/17/-1"), { recursive: true });
  writeFileSync(resolve(base, "data/world.json"), '{"version":1}');
  const original = resolve(base, "data/17/-1/0.gif");
  writeFileSync(original, "image");
  writeFileSync(resolve(base, "data/private.txt"), "private");
  await run();
  assert.deepEqual(list(), [
    { slug: "one", name: "One", configUrl: "./tiles/one/world.json" },
    remote,
  ]);
  const copy = resolve(output, "tiles/one");
  assert.equal(readFileSync(resolve(copy, "17/-1/0.gif"), "utf8"), "image");
  assert(existsSync(resolve(copy, "world.json")));
  assert(!existsSync(resolve(copy, "private.txt")));
  config([remote, remote]);
  await assert.rejects(run(), /duplicate/);
  assert(existsSync(copy));
  config([remote]);
  await run();
  assert(!existsSync(copy));
  assert.deepEqual(list(), [remote]);
  assert.equal(readFileSync(original, "utf8"), "image");
  assert.deepEqual(JSON.parse(readFileSync(file, "utf8")), { worlds: [remote] });
});
