import { VitePWA } from "vite-plugin-pwa";
import { execFileSync } from "node:child_process";
import { standaloneData } from "./scripts/standalone-build";
import { defineConfig } from "vite-plus";
import { fileURLToPath } from "node:url";
import { resolve } from "node:path";

const root = fileURLToPath(new URL("web", import.meta.url));

function commitSha() {
  try {
    return execFileSync("git", ["rev-parse", "HEAD"], {
      cwd: root,
      encoding: "utf8",
      stdio: ["ignore", "pipe", "ignore"],
    }).trim();
  } catch {
    return "Unknown";
  }
}

export default defineConfig(({ mode }) => ({
  define: {
    __CATLAS_BUILD_INFO__: JSON.stringify({
      commit: commitSha(),
      builtAt: new Date().toISOString().slice(0, 19).replace("T", " ") + " UTC",
    }),
  },
  base: mode === "standalone" ? "./" : "/",
  root,
  build: { outDir: mode === "standalone" ? "../dist-standalone" : "../dist", emptyOutDir: true },
  server: {
    host: "127.0.0.1",
    proxy: {
      "/api": process.env.CATLAS_API_ORIGIN || "http://127.0.0.1:3000",
      "/bluemap": {
        target: process.env.CATLAS_BLUEMAP_ORIGIN || "https://bluemap.freeserver.pro",
        changeOrigin: true,
        rewrite: (path) => path.replace(/^\/bluemap/, ""),
      },
    },
  },
  plugins: [
    VitePWA({
      strategies: "injectManifest",
      srcDir: ".",
      filename: "tile-worker.ts",
      injectRegister: null,
      includeManifestIcons: false,
      registerType: "prompt",
      devOptions: { enabled: true, type: "module" },
      injectManifest: {
        globPatterns: ["index.html", "assets/**/*.{js,css,wasm}", "icons/*.{png,svg}"],
        // Allow room for the production Wasm with GPUI and embedded fonts.
        maximumFileSizeToCacheInBytes: 32 * 1024 * 1024,
      },
      manifest: {
        name: "Catlas",
        short_name: "Catlas",
        start_url: "./?launch=pwa",
        scope: "./",
        display: "standalone",
        theme_color: "#191e24",
        background_color: "#121b26",
        icons: [
          { src: "icons/icon-192.png", sizes: "192x192", type: "image/png" },
          { src: "icons/icon-512.png", sizes: "512x512", type: "image/png" },
          {
            src: "icons/icon-maskable-512.png",
            sizes: "512x512",
            type: "image/png",
            purpose: "maskable",
          },
        ],
      },
    }),
    {
      name: "catlas-licenses",
      apply: "build",
      writeBundle({ dir }) {
        if (!dir) throw Error("Expected a build output directory");
        execFileSync(process.execPath, [resolve(root, "../scripts/licenses/licenses.mjs"), dir], {
          cwd: resolve(root, "../../.."),
          stdio: "inherit",
        });
      },
    },
    mode === "standalone" && standaloneData(resolve(root, "..")),
  ],
}));
