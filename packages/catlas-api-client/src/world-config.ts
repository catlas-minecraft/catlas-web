export interface TileConfig {
  path: string;
  size: number;
  minZoom: number;
  maxZoom: number;
}
export interface WorldConfig {
  version: 1;
  tiles: TileConfig;
}

export function resolveTiles(value: unknown, base: string): TileConfig {
  const config = value as Partial<WorldConfig> | null;
  const t = config?.tiles;
  if (
    config?.version !== 1 ||
    !t ||
    t.size !== 512 ||
    t.maxZoom !== 17 ||
    !Number.isInteger(t.minZoom) ||
    t.minZoom < 0 ||
    t.minZoom > t.maxZoom ||
    typeof t.path !== "string" ||
    !["{z}", "{x}", "{y}"].every((key) => t.path.includes(key)) ||
    t.path.startsWith("//") ||
    /[{}\\\s]/.test(t.path.replace(/\{[xyz]\}/g, ""))
  ) {
    throw new Error("Invalid world configuration");
  }
  const url = new URL(t.path, base);
  if (!["http:", "https:"].includes(url.protocol)) throw new Error("Invalid tile URL");
  return { ...t, path: url.href.replaceAll("%7B", "{").replaceAll("%7D", "}") };
}

export async function loadTiles(url: string, signal?: AbortSignal) {
  const response = await fetch(url, { signal });
  if (!response.ok) throw new Error("World config HTTP " + response.status);
  return resolveTiles(await response.json(), response.url);
}
