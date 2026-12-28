// Exercise the actual GPUI canvas and the public HTTP boundary without signing in.
const assert = require("node:assert/strict");
module.exports = async function history(browser, origin) {
  const page = await browser.newPage({
    viewport: { width: 1160, height: 730 },
    serviceWorkers: "block",
  });
  const requests = [];
  const user = { id: 1, userId: "tester", username: "Tester" };
  const node = (id, after, x, z, name) => ({
    id,
    kind: "node",
    after,
    direct: true,
    affected: true,
    version: after && id === 1 ? 2 : 1,
    geom: { x, y: 64, z },
    tags: { name },
    members: [],
  });
  const data = {
    "/auth/config": { developerAuthEnabled: false, oidcEnabled: false },
    "/auth/session": { user: null },
    "/worlds/world": {
      id: 1,
      slug: "world",
      name: "World",
      createdBy: user,
      createdAt: "2026-01-01T00:00:00Z",
      configUrl: null,
    },
    "/worlds/world/viewport": {
      nodes: [],
      ways: [],
      wayNodes: [],
      relations: [],
      relationMembers: [],
    },
    "/worlds/world/history": [
      {
        id: 9,
        editorId: user.id,
        editor: "Tester",
        comment: "Market square",
        publishedAt: "2026-01-02T00:00:00Z",
        ordered: true,
        added: 1,
        modified: 1,
        deleted: 1,
      },
    ],
    "/worlds/world/changesets/9/diff": [
      node(1, false, -200, -100, "Market"),
      node(1, true, -200, 100, "West market"),
      node(2, false, 200, -100, "Tower"),
      node(3, true, 200, 100, "Station"),
    ],
  };
  await page.route("**/api/**", (route) => {
    const req = route.request();
    const key = new URL(req.url()).pathname.slice(4);
    requests.push(req.method() + " " + key);
    return route.fulfill({ json: data[key] });
  });
  const colors = {
    added: [49, 219, 133],
    deleted: [255, 82, 100],
    before: [255, 214, 161],
    after: [255, 139, 34],
  };
  // Locate solid marker interiors in the map, excluding the legend and toolbar.
  async function markers(expected) {
    for (let attempt = 0; attempt < 50; attempt++) {
      const png = (await page.screenshot()).toString("base64");
      const hits = await page.evaluate(
        async ({ png, colors }) => {
          const image = new Image();
          image.src = "data:image/png;base64," + png;
          await image.decode();
          const canvas = document.createElement("canvas");
          canvas.width = image.width;
          canvas.height = image.height;
          const ctx = canvas.getContext("2d");
          ctx.drawImage(image, 0, 0);
          const pixels = ctx.getImageData(80, 70, 760, 600).data;
          const hits = {};
          for (const [name, color] of Object.entries(colors)) {
            let x = 0,
              y = 0,
              count = 0;
            for (let i = 0; i < pixels.length; i += 4) {
              if (
                Math.abs(pixels[i] - color[0]) < 6 &&
                Math.abs(pixels[i + 1] - color[1]) < 6 &&
                Math.abs(pixels[i + 2] - color[2]) < 6
              ) {
                x += (i / 4) % 760;
                y += Math.floor(i / 4 / 760);
                count++;
              }
            }
            if (count > 40) hits[name] = [80 + x / count, 70 + y / count];
          }
          return hits;
        },
        { png, colors },
      );
      if (Object.keys(hits).sort().join() === expected.slice().sort().join()) return hits;
      await page.waitForTimeout(100);
    }
    assert.fail("Expected markers " + expected + " after " + requests);
  }
  try {
    await Promise.all([
      page.waitForResponse((r) => r.url().includes("/world/viewport?"), { timeout: 90000 }),
      page.goto(origin + "/worlds/world?webgl"),
    ]);
    const clickFor = async (x, y, suffix) => {
      await Promise.all([
        page.waitForResponse((r) => r.url().endsWith(suffix), { timeout: 15000 }),
        page.mouse.click(x, y),
      ]);
      await page.waitForTimeout(450);
    };
    await page.waitForTimeout(500);
    await clickFor(1020, 28, "/history");
    assert.ok(!requests.some((r) => r.endsWith("/diff")));
    await clickFor(990, 181, "/diff");
    const all = Object.keys(colors);
    const points = await markers(all);
    await page.mouse.click(...points.after);
    await markers(["before", "after"]);
    await page.keyboard.press("Escape");
    await markers(all);
    await page.keyboard.press("Escape");
    await markers([]);
    await clickFor(990, 181, "/diff");
    await markers(all);
    assert.ok(requests.every((r) => r.startsWith("GET ")));
  } finally {
    await page.close();
  }
};
