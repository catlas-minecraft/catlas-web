import assert from "node:assert/strict";
import { test } from "node:test";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fetchMit } from "./license-source.mjs";

const repo = "https://github.com/example/project";
const vcs = { git: { sha1: "a".repeat(40) }, path_in_vcs: "crates/example" };
const template = "Permission is hereby granted, free of charge, to any person";
const text = "Copyright 2026 Example\n" + template;
function cacheFor(t) {
  const cache = mkdtempSync(join(tmpdir(), "catlas-license-"));
  t.after(() => rmSync(cache, { recursive: true, force: true }));
  return cache;
}

await test("search parent directories, cache verified sources, and refetch for a new revision", async (t) => {
  const cache = cacheFor(t);
  const calls = [];
  const request = (url) => {
    calls.push(url);
    return url.endsWith("/crates/LICENSE-MIT")
      ? new Response(text)
      : new Response(null, { status: 404 });
  };
  assert.equal(await fetchMit(repo, vcs, template, cache, request), text);
  assert.ok(calls[0].endsWith("/crates/example/LICENSE-MIT"));
  assert.equal(await fetchMit(repo, vcs, template, cache, assert.fail), text);
  const next = { ...vcs, git: { sha1: "b".repeat(40) } };
  await fetchMit(repo, next, template, cache, request);
  assert.ok(calls.at(-1).includes(next.git.sha1));
});

await test("reject unverifiable sources without caching failures", async (t) => {
  const cache = cacheFor(t);
  const load = (request) => fetchMit(repo, vcs, template, cache, request);
  await assert.rejects(
    load(() => {
      throw Error("offline");
    }),
    /offline/,
  );
  await assert.rejects(
    load(() => new Response(null, { status: 503 })),
    /503/,
  );
  for (const invalid of ["<html>" + text, "<year> " + text, "not MIT", text + " extra terms"]) {
    await assert.rejects(
      load(() => new Response(invalid)),
      /Invalid MIT/,
    );
  }
  await assert.rejects(
    fetchMit("https://example.org/owner/project", vcs, template, cache, assert.fail),
    /GitHub/,
  );
  assert.equal(await load(() => new Response(text)), text);
});
