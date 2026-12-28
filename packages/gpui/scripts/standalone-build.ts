import { cpSync, lstatSync, existsSync, readFileSync, realpathSync, writeFileSync } from "node:fs";
import { relative, resolve, sep } from "node:path";
import type { Plugin } from "vite-plus";

interface World {
  slug: string;
  name: string;
  configUrl: string;
  bluemapUrl?: string;
  bluemapMap?: string;
  source?: string;
}

function readWorlds(base: string, output: string): World[] {
  const file = resolve(base, "standalone.config.json");
  if (!existsSync(file)) {
    console.warn(
      "Missing standalone.config.json. Building an empty list. See standalone.config.example.json.",
    );
    return [];
  }
  const { worlds }: { worlds?: unknown } = JSON.parse(readFileSync(file, "utf8"));
  if (!Array.isArray(worlds)) throw new Error("standalone.config.json requires a worlds array");
  const seen = new Set<string>();
  return worlds.map((world: unknown) => {
    if (!world || typeof world !== "object") throw new Error("Invalid world entry");
    const { slug, name, tileDir, configUrl, bluemapUrl, bluemapMap } = world as Record<
      string,
      unknown
    >;
    const bluemapFields: { bluemapUrl?: string; bluemapMap?: string } = {};
    if (typeof bluemapUrl === "string" && bluemapUrl.trim()) {
      bluemapFields.bluemapUrl = bluemapUrl.trim();
    }
    if (typeof bluemapMap === "string" && bluemapMap.trim()) {
      bluemapFields.bluemapMap = bluemapMap.trim();
    }
    if (
      typeof slug !== "string" ||
      slug.length > 64 ||
      !/^[a-z0-9]+(-[a-z0-9]+)*$/.test(slug) ||
      seen.has(slug)
    )
      throw new Error("Invalid or duplicate world slug: " + slug);
    seen.add(slug);
    if (typeof name !== "string" || !name.trim()) throw new Error("Missing name for " + slug);
    if ((tileDir === undefined) === (configUrl === undefined))
      throw new Error(slug + " requires exactly one of tileDir or configUrl");
    if (tileDir === undefined) {
      if (
        typeof configUrl !== "string" ||
        !/^https?:\/\//i.test(configUrl) ||
        !URL.canParse(configUrl)
      )
        throw new Error("Invalid configUrl for " + slug);
      return { slug, name, configUrl, ...bluemapFields };
    }
    if (typeof tileDir !== "string" || !tileDir.trim())
      throw new Error("Invalid tileDir for " + slug);
    const source = realpathSync(resolve(base, tileDir));
    const out = existsSync(output) ? realpathSync(output) : output;
    if (source === out || source.startsWith(out + sep) || out.startsWith(source + sep))
      throw new Error("tileDir must be separate from dist-standalone: " + source);
    const config = resolve(source, "world.json");
    if (!lstatSync(config).isFile()) throw new Error("Expected file: " + config);
    JSON.parse(readFileSync(config, "utf8"));
    return { slug, name, source, configUrl: "./tiles/" + slug + "/world.json", ...bluemapFields };
  });
}

export function standaloneData(base: string): Plugin {
  const output = resolve(base, "dist-standalone");
  let worlds: World[];
  return {
    name: "catlas-standalone-data",
    apply: "build",
    buildStart() {
      // Validate before Vite empties the output directory.
      worlds = readWorlds(base, output);
    },
    writeBundle() {
      const list = worlds.map(({ source, slug, name, configUrl, bluemapUrl, bluemapMap }) => {
        if (source) {
          cpSync(source, resolve(output, "tiles", slug), {
            recursive: true,
            filter(path) {
              if (lstatSync(path).isSymbolicLink()) return false;
              const key = relative(source, path).split(sep).join("/");
              return (
                key === "" ||
                key === "world.json" ||
                /^\d+(?:\/-?\d+(?:\/-?\d+\.(?:gif|png))?)?$/.test(key)
              );
            },
          });
        }
        return {
          slug,
          name,
          configUrl,
          ...(bluemapUrl ? { bluemapUrl } : {}),
          ...(bluemapMap ? { bluemapMap } : {}),
        };
      });
      writeFileSync(resolve(output, "worlds.json"), JSON.stringify(list, null, 2) + "\n");
    },
  };
}
