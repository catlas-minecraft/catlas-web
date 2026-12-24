/// <reference types="node" />
import type { Browser } from "playwright";
import assert from "node:assert/strict";

export async function checkTiles(browser: Browser, origin: string, png: Buffer) {
  const context = await browser.newContext();
  const page = await context.newPage();
  await context.route("**/api/**", (route) => route.fulfill({ json: {} }));
  const tags: string[] = [];
  let status = 200;
  let tag = '"one"';
  await context.route("**/test-raster", (route) => {
    const etag = route.request().headers()["if-none-match"] || "";
    tags.push(etag);
    return route.fulfill({
      status: status === 200 && etag === tag ? 304 : status,
      ...(status === 200 && etag !== tag
        ? { body: png, contentType: "image/png", headers: { etag: tag } }
        : {}),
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
    const names = await page.evaluate(() => caches.keys());
    assert.equal(names.length, 2);
    await context.route("**/tiles/**", (route) =>
      route.fulfill({ body: png, contentType: "image/png" }),
    );
    await page.goto(origin + "/sample");
    await page.waitForFunction(async () => {
      const names = await caches.keys();
      return names.length === 3 && (await (await caches.open(names[2])).keys()).length > 0;
    });
    console.log("Tile cache passed");
  } finally {
    await context.close();
  }
}
