/// <reference types="node" />
import type { Browser } from "playwright";
import assert from "node:assert/strict";

export async function checkTiles(
  browser: Browser,
  origin: string,
  png: Buffer,
  checkOffline: (page: import("playwright").Page, url: string) => Promise<void>,
) {
  const context = await browser.newContext();
  const page = await context.newPage();
  await context.route("**/api/**", (route) => route.fulfill({ json: {} }));
  const tags: string[] = [];
  let status = 200;
  let headers: Record<string, string> = {};
  let tag = '"one"';
  await context.route("**/test-raster", (route) => {
    const etag = route.request().headers()["if-none-match"] || "";
    tags.push(etag);
    return route.fulfill({
      status: status === 200 && etag === tag ? 304 : status,
      headers: status === 200 ? { ...headers, etag: tag } : headers,
      ...(status === 200 && etag !== tag ? { body: png, contentType: "image/png" } : {}),
    });
  });
  const tile = (reload = false, template = "a") =>
    page.evaluate(
      async ({ reload, template }) => {
        const response = await fetch("/test-raster", {
          credentials: "omit",
          cache: "no-store",
          headers: {
            Accept:
              "image/*, application/x-catlas-" +
              template.repeat(64) +
              (reload ? "-reload" : "") +
              ";q=0",
          },
        });
        if (response.status === 503) return "unavailable";
        if (response.status === 404) return "missing";
        const bitmap = await createImageBitmap(await response.blob());
        bitmap.close();
        return "image";
      },
      { reload, template },
    );
  const controlled = () => page.waitForFunction(() => !!navigator.serviceWorker.controller);
  try {
    await page.goto(origin + "/");
    await controlled();
    assert.equal(await tile(), "image");
    await page.reload();
    await controlled();
    assert.equal(await tile(), "image");
    assert.equal(await tile(true), "image");
    tag = '"two"';
    await tile(true);
    status = 503;
    assert.equal(await tile(true), "image");
    assert.deepEqual(tags, ["", '"one"', '"one"', '"two"']);
    status = 404;
    assert.equal(await tile(true), "missing");
    assert.equal(await tile(), "missing");
    assert.equal(tags.length, 5);

    await page.evaluate(async () => {
      const key = (await caches.keys()).find((key) => key.startsWith("catlas-tiles-v1:"))!;
      const cache = await caches.open(key);
      const [request] = await cache.keys();
      if (!request.headers.has("X-Catlas-Missing")) throw new Error("Missing marker");
      const response = await cache.match(request);
      const remaining = Number(response?.headers.get("X-Catlas-Until")) - Date.now();
      if (remaining < 890000 || remaining > 900000) throw new Error("Invalid 404 lifetime");
      await cache.put(
        request,
        new Response(null, { status: 404, headers: { "X-Catlas-Until": "1" } }),
      );
    });
    status = 200;
    assert.equal(await tile(), "image");
    await tile(false, "b");
    assert.equal(tags.length, 7);
    const remaining = () =>
      page.evaluate(async () => {
        const key = (await caches.keys()).find((k) => k.endsWith("a".repeat(64)))!;
        const response = await (await caches.open(key)).match("/test-raster");
        return response ? Number(response.headers.get("X-Catlas-Until")) - Date.now() : null;
      });
    const within = async (seconds: number) => {
      const ttl = await remaining();
      assert.ok(ttl !== null && Math.abs(ttl - seconds * 1000) < 5000, "Remaining time: " + ttl);
    };
    headers = { "cache-control": "max-age=120, s-maxage=1", age: "30", expires: "0" };
    await tile(true);
    await within(90);
    const calls = tags.length;
    await tile();
    assert.equal(tags.length, calls);
    headers = { "cache-control": "no-cache" };
    await tile(true);
    headers = { "cache-control": "max-age=600" };
    await tile();
    assert.equal(tags.length, calls + 2);
    assert.equal(tags.at(-1), tag);
    await within(600);
    headers = { "cache-control": "max-age=0, must-revalidate" };
    await tile(true);
    status = 503;
    assert.equal(await tile(), "unavailable");
    status = 404;
    headers = { "cache-control": "max-age=300", date: new Date(Date.now() - 60000).toUTCString() };
    assert.equal(await tile(), "missing");
    await within(240);
    headers = { expires: new Date(Date.now() + 120000).toUTCString() };
    await tile(true);
    await within(120);
    status = 200;
    for (const directive of ["private", "no-store"]) {
      headers = { "cache-control": directive };
      assert.equal(await tile(true), "image");
      assert.equal(await remaining(), null);
    }
    const names = await page.evaluate(async () =>
      (await caches.keys()).filter((k) => k.startsWith("catlas-tiles-v1:")),
    );
    assert.equal(names.length, 2);
    await context.route("**/tiles/**", (route) =>
      route.fulfill({ body: png, contentType: "image/png" }),
    );
    await context.route("**/api/worlds/survival", (route) =>
      route.fulfill({
        json: {
          id: 1,
          slug: "survival",
          name: "World",
          configUrl: "/tiles/world/world.json",
          createdAt: "2026-01-01T00:00:00Z",
          createdBy: { id: 1, userId: "tester", username: "Tester" },
        },
      }),
    );
    await context.route("**/tiles/world/world.json", (route) =>
      route.fulfill({
        json: {
          version: 1,
          tiles: { path: "{z}/{x}/{y}.png", size: 512, minZoom: 8, maxZoom: 17 },
        },
      }),
    );
    await page.goto(origin + "/worlds/survival#17/10/5");
    await page.waitForFunction(async () => {
      const names = (await caches.keys()).filter((k) => k.startsWith("catlas-tiles-v1:"));
      return names.length === 3 && !!(await caches.match("/tiles/world/17/0/0.png"));
    });
    // The detail URL was opened directly. No index or private API response is needed.
    await context.route("**/api/worlds/private", (route) =>
      route.fulfill({ json: { slug: "private" }, headers: { "cache-control": "private" } }),
    );
    await page.evaluate(async () => {
      await fetch("/api/worlds/private", { credentials: "omit" });
      await fetch("/api/auth/session", { credentials: "omit" });
    });
    await checkOffline(page, origin + "/worlds/survival#17/10/5");
    const saved = await page.evaluate(async () => {
      const res = await fetch("/api/worlds", { credentials: "omit" });
      return {
        list: (await res.json()).map((w: { slug: string }) => w.slug),
        offline: res.headers.get("X-Catlas-Offline"),
        private: !!(await caches.match("/api/worlds/private")),
        auth: !!(await caches.match("/api/auth/session")),
        maps: Object.keys(localStorage).filter((key) => key.endsWith(":maps")),
      };
    });
    assert.deepEqual(saved, {
      list: ["survival"],
      offline: "1",
      private: false,
      auth: false,
      maps: [],
    });
    console.log("Tile cache and offline launch passed");
  } finally {
    await context.close();
  }
}
