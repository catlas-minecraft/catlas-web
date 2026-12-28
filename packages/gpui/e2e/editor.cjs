// Canvas hit targets use a fixed CSS viewport. Verify rendered actions at the HTTP boundary.
const playwright = require("playwright");
const engine = process.env.CATLAS_BROWSER || "chromium";
const assert = require("node:assert/strict");

const screenshots = process.env.CATLAS_TEST_ARTIFACTS;
async function solidTile(page, color) {
  const png = await page.evaluate((color) => {
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 32;
    const ctx = canvas.getContext("2d");
    ctx.fillStyle = color;
    ctx.fillRect(0, 0, 32, 32);
    return canvas.toDataURL().split(",")[1];
  }, color);
  return { contentType: "image/png", body: Buffer.from(png, "base64") };
}
// Test all samples against the same composited frame. In particular, WebKit
// can still present a previous GPU frame after requestAnimationFrame.
const colors = {
  detail: [128, 64, 128],
  overview: [64, 128, 64],
  empty: [38, 53, 71],
  selected: [255, 188, 83],
  line: [103, 196, 255],
  area: [102, 216, 174],
  vertex: [243, 248, 255],
  grid: [154, 164, 176],
  dark: [25, 30, 36],
  light: [255, 255, 255],
  accent: [110, 229, 186],
};
async function matchesFrame(page, samples) {
  const frame = await page.screenshot();
  return page.evaluate(
    async ({ png, samples, colors }) => {
      const img = new Image();
      img.src = "data:image/png;base64," + png;
      await img.decode();
      const canvas = document.createElement("canvas");
      canvas.width = img.width;
      canvas.height = img.height;
      const ctx = canvas.getContext("2d");
      ctx.drawImage(img, 0, 0);
      return samples.every(([x, y, name]) => {
        const pixel = ctx.getImageData(x, y, 1, 1).data;
        return colors[name].every((value, i) => Math.abs(pixel[i] - value) < 30);
      });
    },
    { png: frame.toString("base64"), samples, colors },
  );
}
async function exercise(browser, backend, origin) {
  const page = await browser.newPage({
    serviceWorkers: "block",
    viewport: { width: 1160, height: 730 },
  });
  page.setDefaultTimeout(15000);
  const errors = [];
  const requests = [];
  const comments = [];
  const uploads = [];
  const tiles = [];
  const detail = await solidTile(page, "#804080");
  const overview = await solidTile(page, "#408040");
  let release;
  const pending = new Promise((resolve) => {
    release = resolve;
  });
  let signedIn = true;
  let usernameSetupPending = true;
  const nameUpdates = [];
  const mockUser = { id: 7, userId: "tester", username: "Tester" };
  const mockWorld = (overrides = {}) => ({
    id: 1,
    name: "World",
    slug: "world",
    configUrl: "/tiles/world/world.json",
    createdAt: "2026-01-01T00:00:00Z",
    createdBy: mockUser,
    ...overrides,
  });
  const mockChangeset = (comment = null, status = "open") => ({
    id: 1,
    status,
    comment,
    createdBy: mockUser,
    createdAt: "2026-01-01T00:00:00Z",
    publishedAt: status === "published" ? "2026-01-01T00:00:00Z" : null,
  });
  let mapData = { nodes: [], ways: [], wayNodes: [], relations: [], relationMembers: [] };
  // Exercise the clipboard boundary without replacing the developer's clipboard.
  await page.addInitScript(() => {
    Object.defineProperty(navigator, "clipboard", {
      value: {
        async writeText(value) {
          window.copied = value;
        },
      },
    });
  });
  const rightClick = async (x, y) => {
    await page.mouse.click(x, y, { button: "right" });
    await frame();
  };
  let created;
  page.on("pageerror", (e) => errors.push(e.message));
  page.on("console", (m) => {
    if (m.text().includes("panicked at")) errors.push(m.text());
  });
  await page.route("**/tiles/**", async (route) => {
    if (route.request().url().endsWith("/world.json"))
      return route.fulfill({
        json: {
          version: 1,
          tiles: { path: "{z}/{x}/{y}.png", size: 512, minZoom: 8, maxZoom: 17 },
        },
      });
    tiles.push(new URL(route.request().url()).pathname);
    if (tiles.at(-1) === "/tiles/world/17/-1/-1.png") return route.fulfill(detail);
    if (tiles.at(-1) === "/tiles/world/16/-1/-1.png") {
      await pending;
      return route.fulfill(overview);
    }
    if (process.env.CATLAS_TEST_TILE && route.request().url().endsWith("/17/0/0.png"))
      return route.fulfill({ path: process.env.CATLAS_TEST_TILE, contentType: "image/png" });
    return route.fulfill({ status: 404, body: "" });
  });
  await page.route("**/api/**", async (route) => {
    const req = route.request();
    const path = new URL(req.url()).pathname.slice(4);
    requests.push(path);
    if (path === "/worlds" && req.method() === "POST") {
      created = req.postDataJSON();
      return route.fulfill({ json: mockWorld(created) });
    }
    if (path === "/worlds" && req.method() === "GET") {
      return route.fulfill({ json: [mockWorld()] });
    }
    if (path === "/auth/username" && req.method() === "PATCH") {
      const { username } = req.postDataJSON();
      nameUpdates.push(username);
      if (username !== null) mockUser.username = username.trim();
      usernameSetupPending = false;
      return route.fulfill({ json: { user: mockUser, usernameSetupPending } });
    }
    if (path === "/auth/session" && req.method() === "DELETE") {
      signedIn = false;
      return route.fulfill({ status: 204, body: "" });
    }
    if (path === "/auth/oidc/login") {
      signedIn = true;
      const target = new URL(req.url()).searchParams.get("returnTo");
      const [path, hash] = target.split("#");
      assert.equal(path, "/worlds/world");
      assert.ok(hash);
      return route.fulfill({
        contentType: "text/html",
        body: `<meta http-equiv="refresh" content="0;url=${path}${backend}#${hash}">`,
      });
    }
    if (path.endsWith("/changesets") && req.method() === "GET") {
      return route.fulfill({ json: [] });
    }
    if (path.endsWith("/changesets") && req.method() === "POST") {
      const comment = req.postDataJSON().comment ?? null;
      comments.push(comment);
      return route.fulfill({ json: mockChangeset(comment, "open") });
    }
    if (path.endsWith("/publish") && req.method() === "POST") {
      return route.fulfill({ json: mockChangeset(comments.at(-1) ?? null, "published") });
    }
    if (path.endsWith("/abandon") && req.method() === "POST") {
      return route.fulfill({ status: 204, body: "" });
    }
    if (path.endsWith("/upload")) {
      uploads.push(req.postDataJSON());
      if (uploads.length === 1) return route.fulfill({ status: 409, body: "Conflict" });
      return route.fulfill({
        json: {
          nodes: [{ oldId: uploads.at(-1).create.nodes[0].id, newId: 55, newVersion: 1 }],
          ways: [],
          relations: [],
        },
      });
    }
    const json = path.endsWith("/viewport")
      ? mapData
      : path.endsWith("/session")
        ? { user: signedIn ? mockUser : null, usernameSetupPending }
        : path.endsWith("/config")
          ? { oidcEnabled: true, developerAuthEnabled: false }
          : mockWorld({ slug: path.replace(/^\/worlds\//, "") || "world" });
    return route.fulfill({ json });
  });
  const wait = async (pred) => {
    for (let i = 0; i < 120; i++) {
      if (await pred()) return;
      if (errors.length) break;
      await page.waitForTimeout(100);
    }
    throw new Error(
      JSON.stringify({ errors, requests, boot: await page.locator("#boot").textContent() }),
    );
  };
  const frame = () =>
    page.evaluate(
      () =>
        new Promise((r) =>
          requestAnimationFrame(() =>
            requestAnimationFrame(() => requestAnimationFrame(() => r(true))),
          ),
        ),
    );
  const capture = async (name) => {
    if (screenshots) await page.screenshot({ path: screenshots + "/catlas-" + name + ".png" });
  };
  const click = async (x, y) => {
    await page.mouse.click(x, y);
    await frame();
  };
  try {
    await page.goto(origin + "/" + backend);
    await wait(() => requests.includes("/worlds"));
    await frame();
    await wait(() => requests.includes("/auth/session"));
    await frame();
    await capture("setup-name");
    if (backend) {
      await page.keyboard.press("Escape");
    } else {
      await page.keyboard.press("End");
      await page.keyboard.insertText("駅");
      await frame();
      await page.keyboard.press("Enter");
    }
    await wait(() => nameUpdates.length === 1);
    assert.deepEqual(nameUpdates, [backend ? null : "Tester駅"]);
    await frame();
    await capture("home");
    await click(965, 168);
    await capture("create");
    await page.keyboard.insertText("Test World");
    await frame();
    await click(580, 370);
    await page.keyboard.insertText("test-map");
    const configUrl = "/custom/world.json";
    {
      await click(580, 476);
      await page.keyboard.insertText(configUrl);
    }
    await frame();
    await capture("filled");
    await page.setViewportSize({ width: 390, height: 760 });
    await frame();
    await capture("mobile-form");
    await page.setViewportSize({ width: 1160, height: 730 });
    await frame();
    await page.mouse.click(768, 576);
    await wait(() => created);
    assert.deepEqual(created, {
      name: "Test World",
      slug: "test-map",
      configUrl,
    });
    await page.waitForURL((url) => url.pathname === "/worlds/test-map");
    signedIn = false;
    requests.length = 0;
    tiles.length = 0;
    await page.goto(origin + "/worlds/world" + backend + "#17/10/5");
    await wait(
      () =>
        requests.includes("/worlds/world/viewport") && tiles.includes("/tiles/world/17/-1/-1.png"),
    );
    assert.ok(tiles.every((path) => path.startsWith("/tiles/")));
    await frame();
    const expectMap = (...samples) => wait(() => matchesFrame(page, samples));
    await page.keyboard.press("1");
    await click(335, 215);
    await page.mouse.move(400, 250);
    await expectMap([335, 215, "detail"], [400, 250, "detail"], [1000, 300, "empty"]);
    await capture("viewer");
    if (engine === "chromium") {
      const session = await page.context().newCDPSession(page);
      const touch = (type, x, y) =>
        session.send("Input.dispatchTouchEvent", { type, touchPoints: x ? [{ x, y }] : [] });
      const at = (hash) => page.waitForURL((url) => url.hash === hash);
      await touch("touchStart", 350, 260);
      await touch("touchMove", 410, 300);
      await at("#17/-50/-35");
      // Turn without lifting, even after a viewport refresh.
      await touch("touchMove", 410, 380);
      await at("#17/-50/-115");
      await touch("touchEnd");
      await touch("touchStart", 410, 380);
      await touch("touchMove", 350, 260);
      await at("#17/10/5");
      await touch("touchEnd");
      // Pinch around (400, 260), away from the viewport center.
      const pinch = (type, radius) =>
        session.send("Input.dispatchTouchEvent", {
          type,
          touchPoints: [
            { x: 400 - radius, y: 260, id: 1 },
            { x: 400 + radius, y: 260, id: 2 },
          ],
        });
      await pinch("touchStart", 50);
      await pinch("touchMove", 100);
      await at("#18/-80/-60.5");
      await pinch("touchMove", 50);
      await at("#17/10/5");
      await touch("touchEnd");
      await session.detach();
      await frame();
    }
    await rightClick(335, 215);
    await capture("viewer-menu");
    await click(420, 285);
    assert.equal(await page.evaluate(() => window.copied), origin + "/tiles/world/17/-1/-1.png");
    await rightClick(335, 215);
    await click(420, 257);
    assert.equal(await page.evaluate(() => window.copied), "-235.0, -171.0");
    await page.evaluate(() => {
      const write = navigator.clipboard.writeText.bind(navigator.clipboard);
      navigator.clipboard.writeText = async () => {
        navigator.clipboard.writeText = write;
        window.denied = true;
        throw new DOMException("Denied", "NotAllowedError");
      };
    });
    await rightClick(335, 215);
    await click(420, 285);
    await wait(() => page.evaluate(() => window.denied));
    await capture("copy-denied");
    assert.equal(await page.evaluate(() => window.copied), "-235.0, -171.0");
    const restoreDraft = async () => {
      await expectMap([735, 382, "accent"], [420, 260, "dark"]);
      await capture("restore-dialog");
      await click(760, 382);
      await expectMap([1000, 300, "dark"], [420, 340, "selected"]);
    };
    const signIn = async (restore = false) => {
      const viewport = page.waitForRequest("**/worlds/world/viewport?**");
      await page.mouse.click(1114, 26);
      await wait(() => signedIn);
      if (restore) await restoreDraft();
      await viewport;
      await expectMap([1000, 300, "dark"]);
    };
    await signIn();
    assert.equal(new URL(page.url()).hash, "#17/10/5");
    await page.evaluate(() => (location.hash = "#17/0/0"));
    await frame();
    await capture("workspace");
    // First zoom out, with the replacement deliberately withheld.
    await expectMap([335, 215, "detail"], [135, 215, "detail"]);
    await click(817, 649);
    await wait(() => tiles.includes("/tiles/world/16/-1/-1.png"));
    await expectMap([335, 215, "detail"], [135, 215, "empty"]);
    release();
    await expectMap([335, 215, "overview"], [135, 215, "overview"]);
    await click(817, 611);
    await expectMap([335, 215, "detail"], [135, 215, "detail"]);
    // A near miss on the draft start closes only after three vertices.
    await page.keyboard.press("3");
    await frame();
    await page.mouse.move(300, 220);
    await expectMap([300, 220, "selected"]);
    await click(300, 220);
    await click(400, 220);
    await click(308, 220);
    await click(400, 320);
    await page.mouse.move(308, 220);
    await expectMap([293, 220, "selected"], [350, 270, "selected"]);
    await capture("close-area");
    await click(308, 220);
    await expectMap([300, 220, "vertex"], [350, 270, "selected"]);
    await click(492, 691);
    await expectMap([300, 220, "detail"], [350, 270, "detail"]);
    // At z22 an area grid cell spans 32px. Preview and commit its center.
    for (let i = 0; i < 5; i++) await click(817, 611);
    await page.keyboard.press("3");
    await frame();
    await page.mouse.move(313, 231);
    await expectMap([300, 231, "selected"], [313, 231, "detail"]);
    await click(313, 231);
    await click(396, 231);
    await click(396, 327);
    await click(313, 231);
    await expectMap([300, 231, "selected"]);
    await click(308, 231);
    await expectMap([300, 231, "vertex"]);
    // Both midpoint insertion and vertex movement follow the grid before release.
    await page.mouse.move(348, 231);
    await page.mouse.down();
    await page.mouse.move(345, 169, { steps: 4 });
    await expectMap([332, 167, "selected"], [345, 169, "detail"]);
    await page.mouse.up();
    await expectMap([332, 167, "selected"], [345, 169, "detail"]);
    await click(492, 691);
    await expectMap([332, 167, "detail"]);
    await page.mouse.move(300, 231);
    await page.mouse.down();
    await page.mouse.move(281, 212, { steps: 4 });
    await expectMap([268, 199, "vertex"], [300, 206, "area"]);
    await capture("snapped-drag");
    await page.mouse.up();
    await expectMap([268, 199, "selected"], [300, 206, "area"]);
    await click(492, 691);
    await expectMap([300, 231, "selected"]);
    await click(492, 691);
    for (let i = 0; i < 5; i++) await click(817, 649);
    await page.keyboard.press("2");
    await frame();
    await capture("draw-line-picker");
    // Select 鉄道路線 in Draw Line mode; picker collapses to selected feature card.
    await click(980, 315);
    await capture("draw-line-selected");
    await click(380, 280);
    await click(520, 340);
    await page.keyboard.press("Enter");
    await frame();
    await capture("feature-editor");
    // Check the segment itself, away from the dragged handle and the midpoint.
    await expectMap([380, 280, "vertex"], [415, 295, "selected"]);
    // A dragged midpoint splits the preview in two. Releasing outside cancels it.
    await page.mouse.move(450, 310);
    await page.mouse.down();
    await page.mouse.move(450, 210, { steps: 4 });
    await frame();
    await expectMap([415, 245, "selected"], [478, 262, "selected"], [415, 295, "detail"]);
    await page.mouse.move(935, 210);
    await page.mouse.up();
    await frame();
    await expectMap([415, 295, "selected"], [415, 245, "detail"]);
    await page.mouse.move(380, 280);
    await page.mouse.down();
    await page.mouse.move(380, 180, { steps: 5 });
    await frame();
    await expectMap([415, 220, "selected"], [415, 295, "detail"]);
    await capture("drag");
    await page.mouse.up();
    await frame();
    // One undo for the entire drag, then one for line creation.
    await click(492, 691);
    await expectMap([415, 295, "line"], [415, 220, "detail"]);
    await page.keyboard.press("3");
    await frame();
    await page.mouse.move(374, 280);
    await expectMap([383, 280, "selected"]);
    await page.keyboard.press("Escape");
    await frame();
    await click(492, 691);
    await page.keyboard.press("1");
    await frame();
    await click(420, 340);
    await capture("point");
    // Filter presets via search, then clear and choose Generic Point to add a raw tag inline.
    await click(980, 138);
    await page.keyboard.insertText("鉄道");
    await frame();
    await capture("picker-search");
    await page.keyboard.press("Backspace");
    await page.keyboard.press("Backspace");
    await page.keyboard.press("Escape");
    await frame();
    await page.mouse.move(980, 400);
    await page.mouse.wheel(0, 600);
    await frame();
    await capture("point-scrolled");
    await click(980, 636);
    await capture("form");
    // Focus inline new-tag key input, type key, Enter moves focus to value input.
    await click(920, 355);
    await page.keyboard.type("name");
    await frame();
    await capture("name");
    await page.keyboard.press("Enter");
    await frame();
    await page.keyboard.insertText("駅");
    await frame();
    await capture("text");
    // Reload before blur/Enter. The eventual upload proves both pending fields survived.
    await page.reload();
    await restoreDraft();
    await click(990, 348);
    await page.keyboard.press("Enter");
    await frame();
    await capture("tag");
    await click(1132, 26);
    await click(1020, 158);
    await wait(() => !signedIn);
    await expectMap([1000, 300, "empty"]);
    const drafts = () =>
      page.evaluate(async () =>
        JSON.parse(await window.catlasDraft("list", "draft:7:world:", "", "")),
      );
    assert.equal((await drafts()).length, 1);
    await signIn(true);
    await capture("restored");
    await click(945, 26);
    await capture("review");
    // Enter a multi-line changeset comment inline, hit a conflict once (preserving the comment),
    // then retry via the keyboard shortcut.
    await click(1010, 646);
    await page.keyboard.insertText("map edit");
    await page.keyboard.press("Enter");
    await page.keyboard.insertText("added station");
    await frame();
    await capture("review-comment");
    await page.reload();
    await restoreDraft();
    await click(945, 26);
    const count = requests.filter((p) => p.endsWith("/viewport")).length;
    await click(1010, 702);
    await wait(() => requests.some((p) => p.endsWith("/abandon")));
    await frame();
    await capture("review-conflict");
    await click(1010, 622);
    await page.keyboard.press(process.platform === "darwin" ? "Meta+Enter" : "Control+Enter");
    await wait(() => requests.some((p) => p.endsWith("/publish")));
    await frame();
    // Wait for the post-publish viewport reload before closing the app.
    await wait(() => requests.filter((p) => p.endsWith("/viewport")).length > count);
    assert.deepEqual(comments, ["map edit\nadded station", "map edit\nadded station"]);
    assert.equal(uploads.length, 2);
    assert.deepEqual(uploads[0].create.ways, []);
    assert.equal((await drafts()).length, 0);
    assert.deepEqual(uploads[0], uploads[1]);
    assert.deepEqual(uploads[0].create.nodes[0].tags, { name: "駅" });
    assert.equal(uploads[0].create.nodes.length, 1);
    await click(1132, 26);
    await capture("account-menu");
    await click(1020, 126);
    await capture("edit-name");
    await page.keyboard.press("End");
    await page.keyboard.insertText("猫");
    await frame();
    await page.keyboard.press("Enter");
    await wait(() => nameUpdates.length === 2);
    assert.equal(nameUpdates[1], backend ? "Tester猫" : "Tester駅猫");
    await frame();
    await click(1132, 26);
    await click(1020, 158);
    await wait(() => !signedIn);
    await frame();
    await capture("signed-out");
    // Open settings from header utility group, switch theme & page, and close with Escape.
    await click(1060, 26);
    await capture("settings-general-dark");
    await click(813, 310);
    await capture("settings-general-light");
    await click(304, 229);
    await page.waitForTimeout(200);
    await frame();
    await capture("settings-cache-light");
    await click(304, 269);
    await capture("settings-build-light");
    await require("./build-info.cjs")(page, "Standard");
    // Rendering > catlas controls the persistent 2D grid.
    await click(304, 189);
    await capture("settings-rendering");
    await click(577, 195);
    await click(904, 268);
    await capture("settings-grid-on");
    await page.keyboard.press("Escape");
    await frame();
    await expectMap([580, 500, "grid"]);
    await capture("debug-grid");
    await page.reload();
    await expectMap([5, 5, "light"], [580, 500, "grid"]);
    await page.goto(origin + "/worlds/test-map" + backend);
    await expectMap([5, 5, "light"], [580, 500, "grid"]);
    await click(1060, 26);
    await click(555, 310);
    await click(304, 189);
    await click(577, 195);
    await click(904, 268);
    await click(304, 229);
    await page.waitForTimeout(200);
    await frame();
    await capture("settings-cache-dark");
    await page.setViewportSize({ width: 390, height: 760 });
    await frame();
    await capture("settings-mobile");
    await click(327, 98);
    await capture("settings-build-mobile");
    await page.setViewportSize({ width: 1160, height: 730 });
    await page.waitForTimeout(250);
    await frame();
    await page.keyboard.press("Escape");
    await frame();
    await expectMap([580, 500, "empty"]);
    await capture("settings-closed");
    if (!backend) {
      await page.evaluate(() => localStorage.setItem("catlas:preferences:v1", "{"));
      await page.reload();
      await expectMap([5, 5, "dark"], [580, 500, "empty"], [335, 215, "detail"]);
      await page.addInitScript(() => {
        Object.defineProperty(window, "localStorage", {
          get() {
            throw new DOMException("Storage blocked", "SecurityError");
          },
        });
      });
      await page.reload();
      await expectMap([5, 5, "dark"], [335, 215, "detail"]);
      await click(1060, 26);
      await click(813, 310);
      await page.keyboard.press("Escape");
      await expectMap([5, 5, "light"]);
    }
    const previousUrl = page.url();
    const worldUrl = origin + "/worlds/world" + backend;
    const viewport = () =>
      page.waitForRequest("**/worlds/world/viewport?**").then((req) => {
        const [x, z, right, bottom] = new URL(req.url()).searchParams
          .get("bbox")
          .split(",")
          .map(Number);
        return [(x + right) / 2, (z + bottom) / 2, right - x];
      });
    // Hold the first viewport until the pan supersedes it.
    let stale;
    await page.route(
      "**/worlds/world/viewport?**",
      (route) => {
        stale = route;
      },
      { times: 1 },
    );
    const initial = viewport();
    await page.goto(worldUrl + "#17.5/120.25/-45");
    const [x, z, width] = await initial;
    assert.ok(Math.abs(x - 120.25) < 0.001 && Math.abs(z + 45) < 0.001);
    const historyLength = () => page.evaluate(() => history.length);
    const before = await historyLength();
    await wait(() => stale);
    const updated = page.waitForResponse("**/worlds/world/viewport?**");
    await page.mouse.move(330, 300);
    await page.mouse.down();
    await page.mouse.move(390, 330, { steps: 5 });
    await page.mouse.up();
    await wait(() => !page.url().endsWith("#17.5/120.25/-45"));
    assert.ok((await updated).ok());
    await stale.fulfill({ json: mapData });
    await wait(() => stale.request().failure());
    await click(1122, 649);
    await wait(() => page.url().startsWith(worldUrl + "#16.5/"));
    assert.equal(await historyLength(), before);
    const [, targetX, targetZ] = new URL(page.url()).hash.split("/").map(Number);
    const restored = viewport();
    await page.reload();
    const [rx, rz, rw] = await restored;
    assert.ok(Math.abs(rx - targetX) < 0.01 && Math.abs(rz - targetZ) < 0.01);
    assert.ok(Math.abs(rw - 2 * width) < 0.01);
    await page.goBack();
    await page.waitForURL(previousUrl);
    await page.goto(worldUrl + "#99/3/-2");
    await page.waitForURL(worldUrl + "#22/3/-2");
    await page.evaluate(() => (location.hash = "#NaN/1/2"));
    await page.waitForURL(worldUrl + "#17/0/0");
    await page.evaluate(() => (location.hash = "#16.50/-2.50/4"));
    await page.waitForURL(worldUrl + "#16.5/-2.5/4");
    if (backend) {
      signedIn = true;
      mapData = {
        nodes: [-180, -80, 20, 120].map((x, i) => ({
          id: i + 1,
          version: 1,
          tags: i === 3 ? { name: "POI" } : {},
          geom: { x, y: 0, z: -100 },
          deletedAt: null,
          changesetId: 1,
        })),
        ways: [
          {
            id: 11,
            version: 1,
            tags: { name: "A" },
            geometryKind: "line",
            isClosed: false,
            deletedAt: null,
            changesetId: 1,
          },
          {
            id: 12,
            version: 1,
            tags: { name: "B" },
            geometryKind: "line",
            isClosed: false,
            deletedAt: null,
            changesetId: 1,
          },
        ],
        wayNodes: [
          { wayId: 11, seq: 0, nodeId: 1, changesetId: 1 },
          { wayId: 11, seq: 1, nodeId: 2, changesetId: 1 },
          { wayId: 11, seq: 2, nodeId: 3, changesetId: 1 },
          { wayId: 12, seq: 0, nodeId: 3, changesetId: 1 },
          { wayId: 12, seq: 1, nodeId: 4, changesetId: 1 },
        ],
        relations: [],
        relationMembers: [],
      };
      await page.goto(origin + "/worlds/test-map" + backend + "#17/0/0");
      await expectMap([348, 291, "vertex"]);
      await click(1132, 26);
      await click(1020, 158);
      await wait(() => !signedIn);
      // Closing the sidebar shifts the map center from x=427.5 to x=580.
      await expectMap([500, 291, "line"], [700, 291, "vertex"]);
      signedIn = true;
      await page.reload();
      await expectMap([348, 291, "vertex"]);
      await rightClick(273, 291);
      await click(328, 361);
      assert.equal(await page.evaluate(() => window.copied), "way/11");
      await rightClick(273, 291);
      await click(328, 333);
      await expectMap([273, 291, "selected"]);
      // Dismissing the menu must preserve the selected line.
      await rightClick(273, 291);
      await page.keyboard.press("Escape");
      await frame();
      await rightClick(348, 291);
      await capture("split-menu");
      await click(408, 361);
      await expectMap([373, 291, "line"]);
      await rightClick(373, 291);
      await click(438, 361);
      await expectMap([373, 291, "selected"]);
      for (const accept of [false, true]) {
        await rightClick(478, 291);
        const dialog = page.waitForEvent("dialog").then(async (prompt) => {
          const message = prompt.message();
          await (accept ? prompt.accept() : prompt.dismiss());
          assert.match(message, /selected line \(#11\)/);
        });
        await Promise.all([dialog, click(533, 361)]);
        await expectMap([478, 291, accept ? "selected" : "line"]);
      }
    }
    assert.deepEqual(errors, []);
    console.log(engine, backend || "auto", "passed");
  } finally {
    release();
    await capture("final");
    await page.close();
  }
}
(async () => {
  const browser = await playwright[engine].launch(
    engine === "chromium"
      ? { channel: process.env.CHROME_CHANNEL || undefined, args: ["--enable-unsafe-swiftshader"] }
      : {},
  );
  let server;
  try {
    const { preview } = await import("vite-plus");
    server = await preview({
      // The test server must never proxy a request to a running development API.
      configFile: false,
      build: { outDir: require("node:path").join(__dirname, "../dist") },
      preview: { port: 0, host: "127.0.0.1" },
    });
    const url = "http://127.0.0.1:" + server.httpServer.address().port;
    if (engine === "chromium") {
      const { checkTiles } = await import("./tile-cache.ts");
      const page = await browser.newPage();
      const tile = await solidTile(page, "#804080");
      await page.close();
      await checkTiles(browser, url, tile.body, async (map, expected) => {
        await require("./pwa.cjs")(map, url + "/", expected);
        for (let i = 0; i < 50; i++) {
          if (await matchesFrame(map, [[720, 420, "detail"]])) return;
          await map.waitForTimeout(100);
        }
        assert.fail("Cached tile missing after offline launch");
      });
    }
    await require("./drafts.cjs")(browser, url);
    await require("./history.cjs")(browser, url);
    await require("./bluemap.cjs")(browser, url);
    for (const backend of ["", "?webgl"]) await exercise(browser, backend, url);
  } finally {
    await browser.close();
    await server?.close();
  }
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
