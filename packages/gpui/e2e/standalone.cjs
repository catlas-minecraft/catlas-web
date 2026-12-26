const { chromium } = require("playwright");
const assert = require("node:assert/strict");
const { createServer } = require("node:http");
const { readFileSync } = require("node:fs");
const paths = require("node:path");

async function test() {
  const browser = await chromium.launch({ args: ["--enable-unsafe-swiftshader"] });
  const requests = [];
  const list = ["alpha", "beta"].map((slug) => ({
    slug,
    name: slug,
    configUrl: "./tiles/" + slug + "/world.json",
  }));
  const server = createServer((req, res) => {
    const path = new URL(req.url, "http://localhost").pathname;
    requests.push(path);
    const file = path.replace(/^\/(catlas\/)?/, "") || "index.html";
    res.setHeader(
      "Content-Type",
      {
        ".html": "text/html",
        ".js": "text/javascript",
        ".wasm": "application/wasm",
        ".png": "image/png",
      }[paths.extname(file)] || "application/json",
    );
    if (file === "worlds.json") return res.end(JSON.stringify(list));
    if (file.endsWith("/world.json"))
      return res.end(
        JSON.stringify({
          version: 1,
          tiles: { path: "{z}/{x}/{y}.png", size: 512, minZoom: 8, maxZoom: 17 },
        }),
      );
    if (file.endsWith("/17/0/0.png"))
      return res.end(
        Buffer.from(
          "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=",
          "base64",
        ),
      );
    if (/^(index\.html|licenses\.html|tile-worker\.js|assets\/[\w.-]+)$/.test(file))
      return res.end(readFileSync(paths.join(__dirname, "../dist-standalone", file)));
    res.writeHead(404).end();
  });
  try {
    await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
    for (const prefix of ["/", "/catlas/"]) {
      const page = await browser.newPage({ viewport: { width: 1160, height: 730 } });
      page.setDefaultTimeout(10000);
      const base = "http://127.0.0.1:" + server.address().port + prefix;
      const manifest = page.waitForResponse(base + "worlds.json");
      await page.goto(base);
      await manifest;
      await page.waitForTimeout(750);
      const popup = page.context().waitForEvent("page", { timeout: 5000 });
      await page.mouse.click(580, 714);
      const licenses = await popup;
      await licenses.waitForURL(base + "licenses.html");
      await licenses.getByRole("searchbox").waitFor();
      await licenses.close();
      const opened = page.waitForResponse("**/tiles/*/world.json");
      await page.mouse.click(250, 245);
      await opened;
      await page.waitForURL((url) => url.searchParams.has("world"));
      for (const { slug } of list) {
        const url = base + "?world=" + slug + "#17/10/5";
        await page.goto(url);
        const tile = prefix + "tiles/" + slug + "/17/0/0.png";
        for (let i = 0; i < 100 && !requests.includes(tile); i++) await page.waitForTimeout(100);
        assert(requests.includes(tile));
        await page.waitForFunction(
          async ([key, path]) => {
            for (const name of await caches.keys())
              if (name.startsWith(key) && (await (await caches.open(name)).match(path)))
                return true;
            return false;
          },
          ["catlas-tiles-v1:" + slug + ":", base + "tiles/" + slug + "/17/0/0.png"],
        );
        await page.reload();
        await page.waitForFunction(
          () =>
            navigator.serviceWorker.controller &&
            document.querySelector("#boot").textContent === "",
        );
        assert.equal(new URL(page.url()).hash, "#17/10/5");
      }
      await page.close();
    }
    assert.deepEqual(
      requests.filter((path) => path.includes("/api/")),
      [],
    );
    console.log("Standalone passed");
  } finally {
    server.close();
    await browser.close();
  }
}
test().catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
