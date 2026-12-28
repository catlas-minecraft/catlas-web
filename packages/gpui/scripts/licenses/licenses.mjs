import { fetchMit } from "./license-source.mjs";
import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync, readdirSync, mkdirSync, copyFileSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "../..");
const read = (path) => readFileSync(path, "utf8");
const run = (cmd, ...args) =>
  execFileSync(cmd, args, { encoding: "utf8", maxBuffer: 64 * 1024 * 1024 }).trim();
const escape = (value) =>
  value
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");

export function entry(name, version, id, text, repo, source) {
  if (!text.trim() || /<copyright holders>|<year> <owner>/i.test(text))
    throw Error("Missing notice for " + name);
  const link = repo?.startsWith("https://") ? `<a href="${escape(repo)}">Project</a>` : "";
  return `<details><summary>${escape(name)} <small>${escape(version)}</small><b>${escape(id)}</b></summary>
  ${link} ${source ? ` · <a download href="license-sources/${source}">Download source under MPL 2.0</a>` : ""}
  <pre>${escape(text)}</pre></details>`;
}

async function generate(output) {
  const sources = join(output, "license-sources");
  const cache = join(root, "../../target/license-cache");
  if (run("cargo-about", "--version") !== "cargo-about 0.9.0")
    throw Error("Install cargo-about 0.9.0");
  // cargo-about reads metadata for every workspace target, even with target filtering.
  run("cargo", "fetch", "--locked");
  const report = JSON.parse(
    run(
      "cargo-about",
      "generate",
      "--frozen",
      "--manifest-path",
      join(root, "crates/catlas-app/Cargo.toml"),
      "-c",
      join(here, "about.toml"),
      "--format",
      "json",
    ),
  );
  // Exclude host-only proc macros and their dependencies.
  const tree = run(
    "cargo",
    "tree",
    "--frozen",
    "-p",
    "catlas-app",
    "--target",
    "wasm32-unknown-unknown",
    "-e",
    "normal,no-proc-macro",
    "--prefix",
    "none",
    "--format",
    "{p}",
  );
  const { packages } = JSON.parse(
    run("cargo", "metadata", "--frozen", "--no-deps", "--format-version", "1"),
  );
  const workspace = new Set(packages.map(({ name, version }) => name + " v" + version));
  const pending = new Set(
    tree
      .split("\n")
      .map((line) => line.split(" ").slice(0, 2).join(" "))
      .filter((key) => !workspace.has(key)),
  );
  const groups = new Map();
  for (const l of report.licenses)
    for (const { crate: c } of l.used_by) {
      const key = c.name + " v" + c.version;
      if (!pending.has(key)) continue;
      if (!groups.has(key)) groups.set(key, { c, licenses: [] });
      groups.get(key).licenses.push(l);
    }
  for (const key of groups.keys()) pending.delete(key);
  if (pending.size) throw Error("Unlicensed packages: " + [...pending].join(", "));

  mkdirSync(sources, { recursive: true });
  let icons;
  const rows = await Promise.all(
    [...groups.keys()]
      .sort((a, b) => a.localeCompare(b, "en"))
      .map(async (key) => {
        const { c, licenses } = groups.get(key);
        const dir = dirname(c.manifest_path);
        const local = (file) => read(join(dir, file));
        const ident = c.name + "@" + c.version;
        if (c.name === "gpui-kit-assets")
          icons = entry(
            "Lucide / Feather",
            "",
            "ISC + MIT",
            local("LICENSE-LUCIDE"),
            "https://lucide.dev",
          );
        let source;
        const ids = [];
        const texts = await Promise.all(
          licenses.map(async (l) => {
            let { id, text } = l;
            if (id === "MPL-2.0") {
              source = `${c.name}-${c.version}.crate`;
              copyFileSync(
                join(dir, "../../../cache", basename(dirname(dir)), source),
                join(sources, source),
              );
            }
            if (!l.source_path) {
              if (ident === "exr@1.74.3") text = local("LICENSE.md");
              else if (ident === "libm@0.2.16" || ident === "chrono@0.4.45")
                text = local("LICENSE.txt");
              else if (ident === "mac@0.1.1") {
                id = "Apache-2.0";
                text = report.licenses.find((item) => item.id === id && !item.source_path).text;
              } else if (ident === "seahash@4.1.0") {
                // No copyright statement in the crate. Credit the declared author separately.
                text =
                  "Author: " +
                  c.authors.join(", ") +
                  "\n" +
                  text.replace("Copyright (c) <year> <copyright holders>", "");
              } else if (id === "MIT") {
                try {
                  text = await fetchMit(
                    c.repository,
                    JSON.parse(local(".cargo_vcs_info.json")),
                    text,
                    cache,
                  );
                } catch (error) {
                  throw new Error("Cannot resolve MIT notice for " + ident, { cause: error });
                }
              } else if (id !== "Apache-2.0") throw Error("Review license for " + ident);
            }
            if (!ids.includes(id)) ids.push(id);
            return text;
          }),
        );
        for (const file of readdirSync(dir).filter((f) => /^notice(\.|$)/i.test(f)))
          texts.push(local(file));
        return entry(c.name, c.version, ids.join(" + "), texts.join("\n\n"), c.repository, source);
      }),
  );
  if (!icons) throw Error("Missing Lucide license");
  const font = entry(
    "IBM Plex Sans",
    "",
    "OFL-1.1",
    read(join(root, "web/public", "IBM-Plex-LICENSE.txt")),
    "https://github.com/IBM/plex",
  );
  const workbox = entry(
    "Workbox",
    JSON.parse(read(new URL(import.meta.resolve("workbox-precaching/package.json")))).version,
    "MIT",
    read(new URL(import.meta.resolve("workbox-precaching/LICENSE"))),
    "https://github.com/GoogleChrome/workbox",
  );
  const html = read(join(here, "licenses.html"))
    .replace("<!-- assets -->", () => font + icons + workbox)
    .replace("<!-- crates -->", () => rows.join("\n"));
  writeFileSync(join(output, "licenses.html"), html);
}
if (process.argv[1] === fileURLToPath(import.meta.url)) await generate(process.argv[2]);
