import { standaloneData } from "./standalone-build.mjs";
import { defineConfig } from "vite-plus";
import { createReadStream, statSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { resolve } from "node:path";

const root = fileURLToPath(new URL("web", import.meta.url));
const world = process.env.CATLAS_TILE_WORLD || "world";
const dir =
  process.env.CATLAS_TILE_DIR ||
  (!process.env.CATLAS_TILE_ORIGIN && world === "world"
    ? fileURLToPath(new URL("target/tiles/world", import.meta.url))
    : undefined);
const tilePath = /^\/([a-z0-9-]+)\/(world\.json|\d+\/-?\d+\/-?\d+\.(?:gif|png))$/;

function tileType(path) {
  if (path.endsWith(".json")) return "application/json";
  return path.endsWith(".gif") ? "image/gif" : "image/png";
}

function installTiles(server) {
  server.middlewares.use("/tiles", (req, res, next) => {
    const match = req.url.match(tilePath);
    if (dir && match?.[1] === world) {
      const file = resolve(dir, match[2]);
      if (statSync(file, { throwIfNoEntry: false })?.isFile()) {
        res.setHeader("Content-Type", tileType(match[2]));
        createReadStream(file).on("error", next).pipe(res);
        return;
      }
    } else if (process.env.CATLAS_TILE_ORIGIN) return next();
    res.writeHead(404).end();
  });
}

export default defineConfig(({ mode }) => ({
  base: mode === "standalone" ? "./" : "/",
  root,
  build: { outDir: mode === "standalone" ? "../dist-standalone" : "../dist", emptyOutDir: true },
  worker: {
    format: "es",
    // Keep the service worker at the origin root for /worlds and /sample.
    rolldownOptions: { output: { entryFileNames: "[name].js" } },
  },
  server: {
    host: "127.0.0.1",
    proxy: {
      "/api": process.env.CATLAS_API_ORIGIN || "http://127.0.0.1:3000",
      ...(process.env.CATLAS_TILE_ORIGIN ? { "/tiles": process.env.CATLAS_TILE_ORIGIN } : {}),
    },
  },
  plugins: [
    mode === "standalone" && standaloneData(resolve(root, "..")),
    {
      name: "catlas-tiles",
      configureServer: installTiles,
      configurePreviewServer: installTiles,
    },
  ],
}));
