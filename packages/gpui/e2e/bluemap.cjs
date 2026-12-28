const assert = require("node:assert/strict");

module.exports = async function testBlueMap(browser, origin) {
  const page = await browser.newPage({
    serviceWorkers: "block",
    viewport: { width: 1160, height: 730 },
  });
  page.setDefaultTimeout(15000);
  const errors = [];
  const bluemapRequests = [];

  page.on("pageerror", (e) => errors.push(e.message));
  page.on("console", (m) => {
    if (m.text().includes("panicked at")) errors.push(m.text());
  });

  // Build tiny valid PNG fixtures inside the browser context.
  const { texDataUrl, lowresPng } = await page.evaluate(() => {
    const c1 = document.createElement("canvas");
    c1.width = 16;
    c1.height = 16;
    const ctx1 = c1.getContext("2d");
    // A torch cap uses rows 6–7. Flipping V samples the brown handle instead.
    ctx1.fillStyle = "#ffdd00";
    ctx1.fillRect(7, 6, 2, 2);
    ctx1.fillStyle = "#805030";
    ctx1.fillRect(7, 8, 2, 8);
    const texDataUrl = c1.toDataURL("image/png");

    // 4x8 lowres PNG (top 4x4 color, bottom 4x4 blocklight=8 + height=64 => G=0, B=64)
    const c2 = document.createElement("canvas");
    c2.width = 4;
    c2.height = 8;
    const ctx2 = c2.getContext("2d");
    const img = ctx2.createImageData(4, 8);
    for (let z = 0; z < 4; z++) {
      for (let x = 0; x < 4; x++) {
        const top = (z * 4 + x) * 4;
        img.data[top] = 75;
        img.data[top + 1] = 155;
        img.data[top + 2] = 65;
        img.data[top + 3] = 255;

        const bot = ((z + 4) * 4 + x) * 4;
        img.data[bot] = 8;
        img.data[bot + 1] = 0;
        img.data[bot + 2] = 64;
        img.data[bot + 3] = 255;
      }
    }
    ctx2.putImageData(img, 0, 0);
    const lowresPng = c2.toDataURL("image/png").split(",")[1];
    return { texDataUrl, lowresPng };
  });
  const lowresBody = Buffer.from(lowresPng, "base64");

  const mockUser = { id: 7, userId: "tester", username: "Tester" };
  const world = {
    id: 2,
    slug: "bm-world",
    name: "BlueMap World",
    configUrl: "/tiles/bm-world/world.json",
    bluemapUrl: "/bluemap",
    bluemapMap: "world",
    createdAt: "2026-01-01T00:00:00Z",
    createdBy: mockUser,
  };

  let worldLoaded = false;
  await page.route("**/api/**", async (route) => {
    const path = new URL(route.request().url()).pathname.slice(4);
    if (path === "/auth/config")
      return route.fulfill({ json: { oidcEnabled: false, developerAuthEnabled: false } });
    if (path === "/auth/session")
      return route.fulfill({ json: { user: null, usernameSetupPending: false } });
    if (path === "/worlds") return route.fulfill({ json: [world] });
    if (path === "/worlds/bm-world") {
      worldLoaded = true;
      return route.fulfill({ json: world });
    }
    if (path === "/worlds/bm-world/viewport") {
      return route.fulfill({
        json: {
          nodes: [
            {
              id: 10,
              version: 1,
              geom: { x: 10, y: 0, z: 10 },
              tags: { place: "base", name: "Central Base" },
              deletedAt: null,
              changesetId: 1,
            },
          ],
          ways: [],
          wayNodes: [],
          relations: [],
          relationMembers: [],
        },
      });
    }
    return route.fulfill({ status: 404, body: "" });
  });

  await page.route("**/tiles/**", async (route) => {
    if (route.request().url().endsWith("/world.json")) {
      return route.fulfill({
        json: {
          version: 1,
          tiles: { path: "{z}/{x}/{y}.png", size: 512, minZoom: 8, maxZoom: 17 },
          bluemap: { url: "/bluemap", map: "world" },
        },
      });
    }
    return route.fulfill({ status: 404, body: "" });
  });

  await page.route("**/bluemap/**", async (route) => {
    const path = new URL(route.request().url()).pathname;
    bluemapRequests.push(path);
    if (path === "/bluemap/settings.json") {
      return route.fulfill({
        json: {
          version: "3.16",
          maps: ["world"],
          minZoomDistance: 5,
          maxZoomDistance: 100000,
          hiresSliderDefault: 100,
          lowresSliderDefault: 1000,
        },
      });
    }
    if (path === "/bluemap/maps/world/settings.json") {
      return route.fulfill({
        json: {
          name: "world",
          hires: { tileSize: [32, 32], scale: [1, 1], translate: [2, 2] },
          lowres: { tileSize: [3, 3], lodFactor: 5, lodCount: 1 },
          startPos: [10, 10],
          skyColor: [0.49, 0.67, 1.0, 1.0],
          ambientLight: 0.1,
        },
      });
    }
    if (path === "/bluemap/maps/world/textures.json") {
      return route.fulfill({
        json: [
          {
            resourcePath: "minecraft:block/torch",
            color: [0.5, 0.31, 0.19, 1.0],
            halfTransparent: false,
            texture: texDataUrl,
          },
        ],
      });
    }
    if (path.endsWith(".json") && path.includes("/tiles/0/")) {
      return route.fulfill({
        json: {
          tileGeometry: {
            type: "BufferGeometry",
            data: {
              attributes: {
                position: { array: [0, 65, 0, 0, 65, 16, 16, 65, 0] },
                normal: { array: [0, 1, 0, 0, 1, 0, 0, 1, 0] },
                color: { array: [1, 1, 1, 1, 1, 1, 1, 1, 1] },
                uv: { array: [7 / 16, 6 / 16, 7 / 16, 8 / 16, 9 / 16, 6 / 16] },
                ao: { array: [1, 1, 1] },
                blocklight: { array: [0, 0, 0] },
                sunlight: { array: [15, 15, 15] },
              },
              groups: [{ materialIndex: 0, start: 0, count: 3 }],
            },
          },
        },
      });
    }
    if (path.endsWith(".png") && path.includes("/tiles/1/")) {
      return route.fulfill({ contentType: "image/png", body: lowresBody });
    }
    return route.fulfill({ status: 404, body: "" });
  });

  const wait = async (check, message = "Timed out waiting for BlueMap state") => {
    for (let i = 0; i < 80; i++) {
      if (await check()) return;
      await page.waitForTimeout(100);
    }
    assert.fail(message);
  };

  try {
    await page.goto(`${origin}/worlds/bm-world#17.5/10/10`);
    await page.waitForFunction(() => document.querySelector("#boot")?.textContent === "");
    await wait(() => worldLoaded);
    await page.waitForTimeout(300);

    // Rendering > BlueMap. Check both choices survive a reload and affect tile loading.
    const preferences = () =>
      page.evaluate(() => JSON.parse(localStorage.getItem("catlas:preferences:v1"))?.bluemap);
    const settingsClick = async (x, y) => {
      await page.mouse.click(x, y);
      await page.waitForTimeout(150);
    };
    await settingsClick(1132, 26);
    await settingsClick(304, 189);
    await settingsClick(904, 391); // BlueMap tile grid, independent of the Catlas grid above
    await page.mouse.wheel(0, 600);
    await page.waitForTimeout(250);
    await settingsClick(870, 469);
    await settingsClick(618, 579);
    assert.deepEqual(await preferences(), { detail: 192, terrain: 800 });
    await page.keyboard.press("Escape");
    worldLoaded = false;
    await page.reload();
    await wait(() => worldLoaded);
    await page.waitForTimeout(300);

    // The view switcher is drawn by GPUI, so check the actual WebGL projection.
    const switchView = async (x, orthographic) => {
      await page.mouse.click(x, 84);
      await page.waitForFunction((expected) => {
        const canvas = document.getElementById("catlas-bluemap-canvas");
        if (canvas?.style.display !== "block") return false;
        const gl = canvas.getContext("webgl2");
        const program = gl.getParameter(gl.CURRENT_PROGRAM);
        if (!program) return false;
        const vp = gl.getUniform(program, gl.getUniformLocation(program, "u_vp"));
        // Orthographic clip W is constant regardless of the vertex position.
        if (!expected) return vp[15] > 1;
        return (
          vp[3] === 0 &&
          vp[7] === 0 &&
          vp[11] === 0 &&
          vp[15] === 1 &&
          // East points right, south points down, and height affects only depth.
          vp[0] > 0 &&
          vp[9] < 0 &&
          vp[4] === 0 &&
          vp[5] === 0
        );
      }, orthographic);
    };
    await switchView(1020, false);

    await wait(
      () =>
        bluemapRequests.includes("/bluemap/settings.json") &&
        bluemapRequests.includes("/bluemap/maps/world/textures.json") &&
        bluemapRequests.some((p) => p.includes("/tiles/0/")),
    );

    // A tile five 32-block columns away is outside the default 100-block radius.
    await wait(() => bluemapRequests.some((p) => p.includes("/tiles/0/x5/")));

    // Verify dedicated WebGL2 canvas is mounted behind GPUI and visible.
    const canvasInfo = await page.evaluate(() => {
      const el = document.getElementById("catlas-bluemap-canvas");
      if (!el) return null;
      return {
        display: el.style.display,
        width: el.width,
        height: el.height,
        zIndex: el.style.zIndex,
      };
    });
    assert.ok(canvasInfo, "Expected #catlas-bluemap-canvas to be mounted");
    assert.equal(canvasInfo.display, "block");
    assert.equal(canvasInfo.zIndex, "0");
    assert.ok(canvasInfo.width > 0 && canvasInfo.height > 0);

    // Check the visible composite so an opaque GPUI surface also fails this test.
    const expectGrid = async () =>
      wait(async () => {
        const shot = await page.screenshot({ clip: { x: 380, y: 180, width: 400, height: 400 } });
        return page.evaluate(async (b64) => {
          const img = new Image();
          img.src = "data:image/png;base64," + b64;
          await img.decode();
          const c = document.createElement("canvas");
          c.width = img.width;
          c.height = img.height;
          const ctx = c.getContext("2d");
          ctx.drawImage(img, 0, 0);
          const pixels = ctx.getImageData(0, 0, c.width, c.height).data;
          let yellow = 0;
          let cyan = 0;
          for (let i = 0; i < pixels.length; i += 4) {
            if (pixels[i] > 180 && pixels[i + 1] > 150 && pixels[i + 2] < 40) yellow++;
            if (pixels[i] < 135 && pixels[i + 1] > 195 && pixels[i + 2] > 140) cyan++;
          }
          return yellow > 100 && cyan > 50;
        }, shot.toString("base64"));
      }, "Expected yellow torch caps and cyan tile boundaries");

    await expectGrid();
    await switchView(1105, true);
    await expectGrid();
    // Selecting Central Base must not resize or shift the BlueMap viewport.
    const viewport = () => page.locator("#catlas-bluemap-canvas").boundingBox();
    const original = await viewport();
    const sidebar = () => page.screenshot({ clip: { x: 940, y: 150, width: 160, height: 180 } });
    const closed = await sidebar();
    await page.mouse.click(580, 391);
    await wait(async () => !(await sidebar()).equals(closed), "Inspector did not open");
    if (process.env.CATLAS_TEST_ARTIFACTS) {
      await page.screenshot({ path: process.env.CATLAS_TEST_ARTIFACTS + "/bluemap-inspector.png" });
    }
    assert.deepEqual(await viewport(), original);
    // Expand the inspector over the map without resizing the camera.
    await page.mouse.move(857, 310);
    await page.mouse.down();
    await page.mouse.move(780, 310, { steps: 5 });
    await page.mouse.up();
    await page.waitForTimeout(150);
    assert.deepEqual(await viewport(), original);
    await page.mouse.click(450, 310);
    await wait(async () => (await sidebar()).equals(closed), "Inspector did not close");
    assert.deepEqual(await viewport(), original);

    // Pick a block inside the translated triangle, away from the center marker.
    const [bx, by] = await page.evaluate(() => {
      Object.defineProperty(navigator, "clipboard", {
        value: {
          async writeText(value) {
            window.copied = value;
          },
        },
      });
      const canvas = document.getElementById("catlas-bluemap-canvas");
      const rect = canvas.getBoundingClientRect();
      const gl = canvas.getContext("webgl2");
      const program = gl.getParameter(gl.CURRENT_PROGRAM);
      const vp = gl.getUniform(program, gl.getUniformLocation(program, "u_vp"));
      return [
        rect.x + (rect.width / 2) * (1 - 37.5 * vp[0]),
        rect.y + (rect.height / 2) * (1 + 5.5 * vp[9]),
      ].map(Math.round);
    });
    // The highlight must be visible outside the menu and clear on dismissal.
    const blockImage = () =>
      page.screenshot({ clip: { x: bx - 10, y: by - 10, width: 20, height: 20 } });
    await page.mouse.move(bx, by);
    const plain = await blockImage();
    await page.mouse.down({ button: "right" });
    await page.mouse.move(bx + 12, by);
    await page.mouse.move(bx, by);
    await page.mouse.up({ button: "right" });
    await page.waitForTimeout(150);
    assert.deepEqual(await blockImage(), plain, "Right drag opened the block menu");
    await page.mouse.click(bx, by, { button: "right" });
    await wait(async () => !(await blockImage()).equals(plain), "Missing block highlight");
    if (process.env.CATLAS_TEST_ARTIFACTS) {
      await page.screenshot({ path: process.env.CATLAS_TEST_ARTIFACTS + "/bluemap-menu.png" });
    }
    await page.mouse.click(bx + 85, by + 42);
    await wait(() => page.evaluate(() => window.copied), "No coordinates copied");
    assert.equal(await page.evaluate(() => window.copied), "-28 64 4");
    await wait(async () => (await blockImage()).equals(plain), "Block stayed highlighted");
    // Fill the initial view, then pan far enough to exceed the 160-tile cache
    // across both views. The original center stays inside the detail radius.
    const hiresRequests = () => bluemapRequests.filter((path) => path.includes("/tiles/0/"));
    const centerTile = "/bluemap/maps/world/tiles/0/x0/z0.json";
    await wait(() => hiresRequests().length >= 135, "Initial detail tiles did not load");
    assert.ok(hiresRequests().includes(centerTile));
    const hashBefore = await page.evaluate(() => location.hash);
    await page.mouse.move(580, 380);
    await page.mouse.down();
    await page.mouse.move(430, 340, { steps: 6 });
    await page.mouse.up();
    await wait(async () => (await page.evaluate(() => location.hash)) !== hashBefore);

    await wait(() => new Set(hiresRequests()).size > 165, "Pan did not fill the tile cache");
    await wait(async () => {
      const lastCount = hiresRequests().length;
      await page.waitForTimeout(350);
      return hiresRequests().length === lastCount;
    }, "Detail tiles kept reloading after panning");
    assert.equal(
      hiresRequests().filter((path) => path === centerTile).length,
      1,
      "A visible detail tile was evicted and fetched again while panning",
    );

    // The pan moved the same block 150 pixels left and 40 pixels up.
    await page.mouse.click(bx - 150, by - 40, { button: "right" });
    await page.waitForTimeout(150);
    await page.mouse.click(bx - 150 + 85, by - 40 + 70);
    await wait(
      () => page.evaluate(() => location.hash.endsWith("/-27.5/4.5")),
      "Center here missed the block",
    );

    await switchView(1020, false);
    await page.mouse.click(954, 84); // 2D
    await wait(async () => {
      return page.evaluate(
        () => document.getElementById("catlas-bluemap-canvas")?.style.display === "none",
      );
    });

    assert.deepEqual(errors, []);
    console.log("bluemap e2e passed");
  } finally {
    await page.close();
  }
};
