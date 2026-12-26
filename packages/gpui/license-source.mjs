import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const names = ["LICENSE-MIT", "LICENSE", "LICENSE.md", "LICENSE-MIT.txt"];
function mitBody(text) {
  const start = text.indexOf("Permission is hereby granted");
  return start < 0 ? "" : text.slice(start).replace(/\s+/g, " ").trim();
}
export async function fetchMit(repository, vcs, template, cache, request = fetch) {
  const repo = /^https:\/\/github\.com\/([\w.-]+\/[\w.-]+?)(?:\.git)?\/?$/.exec(repository)?.[1];
  const commit = vcs.git?.sha1;
  const dirs = vcs.path_in_vcs ? vcs.path_in_vcs.split("/") : [];
  if (
    !repo ||
    !/^[0-9a-f]{40}$/.test(commit) ||
    vcs.git.dirty ||
    [...repo.split("/"), ...dirs].some((s) => !s || s === "." || s === ".." || !/^[\w.-]+$/.test(s))
  )
    throw Error("Expected a GitHub repository and clean Cargo VCS metadata");
  const body = mitBody(template);
  const candidates = [];
  for (let n = dirs.length; n >= 0; n--) {
    for (const name of names) {
      const path = [...dirs.slice(0, n), name].join("/");
      const url = "https://raw.githubusercontent.com/" + repo + "/" + commit + "/" + path;
      const file = join(
        cache,
        createHash("sha256")
          .update(JSON.stringify([dirs, url]))
          .digest("hex") + ".json",
      );
      candidates.push({ url, file });
    }
  }
  function validate(url, text) {
    if (
      !body ||
      mitBody(text) !== body ||
      /<\/?[a-z][^>]*>|\[(year|copyright holders?)\]/i.test(text) ||
      text.includes("\0")
    )
      throw Error("Invalid MIT notice at " + url);
    return text;
  }
  for (const { file, url } of candidates) {
    if (existsSync(file)) {
      const saved = JSON.parse(readFileSync(file, "utf8"));
      if (saved.url !== url) throw Error("Unexpected cached URL for " + url);
      return validate(url, saved.text);
    }
  }
  for (const { url, file } of candidates) {
    const response = await request(url, { redirect: "error", signal: AbortSignal.timeout(12000) });
    if (response.status === 404) continue;
    if (!response.ok) throw Error(url + " returned " + response.status);
    const text = validate(url, await response.text());
    mkdirSync(cache, { recursive: true });
    writeFileSync(file, JSON.stringify({ url, text }));
    return text;
  }
  throw Error("No MIT license found at " + repository + " " + commit);
}
