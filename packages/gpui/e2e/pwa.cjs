const assert = require("node:assert/strict");

// Exercise the installed start_url with a new document and no network or HTTP cache.
module.exports = async function checkPwa(page, base, expected) {
  const build = await page.evaluate(() => window.catlasBuildInfo);
  const manifestUrl = await page.locator('link[rel="manifest"]').evaluate((link) => link.href);
  assert.equal(manifestUrl, base + "manifest.webmanifest");
  const manifest = await page.evaluate(async (url) => (await fetch(url)).json(), manifestUrl);
  assert.equal(manifest.display, "standalone");
  assert.equal(new URL(manifest.scope, manifestUrl).href, base);
  assert.deepEqual(
    manifest.icons.map((icon) => icon.sizes),
    ["192x192", "512x512", "512x512"],
  );
  for (const icon of manifest.icons) {
    const size = await page.evaluate(async (url) => {
      const image = new Image();
      image.src = url;
      await image.decode();
      return image.naturalWidth + "x" + image.naturalHeight;
    }, new URL(icon.src, manifestUrl).href);
    assert.equal(size, icon.sizes);
  }
  const urls = await page.evaluate(async () => {
    const names = await caches.keys();
    const cache = await caches.open(names.find((name) => name.includes("precache")));
    return (await cache.keys()).map((request) => new URL(request.url).pathname);
  });
  assert(urls.some((url) => url.endsWith(".wasm")));
  assert(urls.some((url) => url.endsWith(".js")));
  assert(
    !urls.some((url) => /\/(api|tiles|license-sources)\/|worlds\.json|licenses\.html/.test(url)),
  );
  await page.waitForFunction(
    (hash) =>
      Object.keys(localStorage).some((k) => k.endsWith(":view") && localStorage[k].includes(hash)),
    new URL(expected).hash,
  );
  const context = page.context();
  await context.unrouteAll();
  const session = await context.newCDPSession(page);
  const { installabilityErrors } = await session.send("Page.getInstallabilityErrors");
  assert.deepEqual(installabilityErrors, []);
  await session.send("Network.clearBrowserCache");
  await context.setOffline(true);
  await page.goto(new URL(manifest.start_url, manifestUrl).href);
  await page.waitForURL(expected);
  await page.waitForFunction(() => document.querySelector("#boot")?.textContent === "");
  assert.deepEqual(await page.evaluate(() => window.catlasBuildInfo), build);
};
