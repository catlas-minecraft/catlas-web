import { standaloneData } from "./standalone-build.mjs";
import { defineConfig } from "vite-plus";
import { fileURLToPath } from "node:url";
import { resolve } from "node:path";

const root = fileURLToPath(new URL("web", import.meta.url));

export default defineConfig(({ mode }) => ({
  base: mode === "standalone" ? "./" : "/",
  root,
  build: { outDir: mode === "standalone" ? "../dist-standalone" : "../dist", emptyOutDir: true },
  worker: {
    format: "es",
    // Keep the service worker at the origin root for /worlds.
    rolldownOptions: { output: { entryFileNames: "[name].js" } },
  },
  server: {
    host: "127.0.0.1",
    proxy: {
      "/api": process.env.CATLAS_API_ORIGIN || "http://127.0.0.1:3000",
    },
  },
  plugins: [mode === "standalone" && standaloneData(resolve(root, ".."))],
}));
