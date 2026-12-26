import assert from "node:assert/strict";
import { test } from "node:test";
import { chromium } from "playwright";
import { readFileSync } from "node:fs";
import { entry } from "./licenses.mjs";

await test("reject missing notices and escape untrusted license text", () => {
  for (const text of ["", "  ", "Copyright (c) <year> <copyright holders>"])
    assert.throws(() => entry("sample", "1", "MIT", text), /Missing notice/);
  assert.match(entry("sample", "1", "MIT", "<script>"), /&lt;script&gt;/);
});

await test("license page works without the application", async () => {
  const browser = await chromium.launch();
  try {
    const page = await browser.newPage({ viewport: { width: 360, height: 740 } });
    page.setDefaultTimeout(3000);
    const url = new URL("../../" + (process.argv[2] ?? "dist") + "/licenses.html", import.meta.url);
    await page.goto(url.href);
    const search = page.getByRole("searchbox");
    for (const term of ["IBM Plex Sans", "Lucide / Feather", "Workbox", "gpui "]) {
      await search.fill(term);
      const row = page.locator("details:visible").first();
      await row.locator("summary").press("Enter");
      assert.ok(await row.locator("pre").isVisible());
      assert.match(await row.innerText(), /copyright/i);
      assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
    }
    await search.fill("mpl-2.0");
    const links = await page
      .locator("details:not([hidden]) a[download]")
      .evaluateAll((nodes) => nodes.map((n) => n.href));
    assert.ok(links.length >= 3);
    for (const href of links) assert.equal(readFileSync(new URL(href)).readUInt16BE(), 0x1f8b);
    await search.fill("no-such-library");
    assert.equal(await page.getByRole("status").innerText(), "0 results");
  } finally {
    await browser.close();
  }
});
