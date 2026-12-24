import { expect, test, vi } from "vite-plus/test";
import { resolveTiles, loadTiles } from "@catlas/api-client";

const base = "https://example.org/worlds/a/world.json";
const tiles = { size: 512, minZoom: 8, maxZoom: 17, path: "{z}/{x}/{y}.gif" };
test("resolves paths against the manifest and retains signed coordinate placeholders", () => {
  for (const [path, expected] of [
    [tiles.path, "https://example.org/worlds/a/" + tiles.path],
    ["/" + tiles.path, "https://example.org/" + tiles.path],
    ["https://cdn.example.org/" + tiles.path, "https://cdn.example.org/" + tiles.path],
  ] as const)
    expect(resolveTiles({ version: 1, tiles: { ...tiles, path } }, base).path).toBe(expected);
});
test("rejects malformed or incompatible configurations", () => {
  for (const value of [
    null,
    { version: 2, tiles },
    { version: 1, tiles: { ...tiles, minZoom: 18 } },
    { version: 1, tiles: { ...tiles, path: "{x}" } },
  ])
    expect(() => resolveTiles(value, base)).toThrow();
});
test("reports failed configuration fetches", async () => {
  vi.stubGlobal("fetch", async () => new Response("", { status: 404 }));
  try {
    await expect(loadTiles(base)).rejects.toThrow("404");
  } finally {
    vi.unstubAllGlobals();
  }
});
