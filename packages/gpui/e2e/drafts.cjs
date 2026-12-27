const assert = require("node:assert/strict");

// Exercise real storage, lock lifetimes and recovery across documents in one profile.
module.exports = async function checkDrafts(browser, origin) {
  const context = await browser.newContext({ serviceWorkers: "block" });
  await context.route("**/api/**", (route) => route.fulfill({ status: 404, body: "" }));
  const open = async () => {
    const page = await context.newPage();
    await page.goto(origin);
    await page.waitForFunction(() => !!window.catlasDraft);
    return (action, key, value = "") =>
      page.evaluate(
        ([action, key, value]) => window.catlasDraft(action, key, value, ""),
        [action, key, value],
      );
  };
  const scope = "draft:7:world:";
  try {
    const first = await open();
    const second = await open();
    await first("save", scope, "first");
    const [locked] = JSON.parse(await second("list", scope));
    assert.equal(locked.locked, true);
    await assert.rejects(second("restore", locked.id, "1"));
    await assert.rejects(second("discard", locked.id, "1"));
    await second("save", scope, "second");
    assert.equal(JSON.parse(await first("list", scope)).length, 2);
    assert.deepEqual(JSON.parse(await first("list", "draft:8:world:")), []);
    assert.deepEqual(JSON.parse(await first("list", "draft:7:other:")), []);
    await context.pages()[0].close();
    const third = await open();
    assert.equal(await third("restore", locked.id, "1"), "first");
    await third("remove", scope);
    await second("close", scope);
    const [other] = JSON.parse(await third("list", scope));
    await third("discard", other.id, String(other.revision));
    await context
      .pages()
      .at(-1)
      .evaluate(() => {
        sessionStorage.setItem("draft:7:world", "legacy");
        localStorage.setItem(
          "catlas:recovery:draft:7:world:test",
          JSON.stringify({
            id: "draft:7:world:test",
            time: 1,
            revision: 1,
            summary: "Recovery",
            payload: "recovered",
          }),
        );
      });
    const [recovered, legacy] = JSON.parse(await third("list", scope));
    assert.equal(await third("restore", recovered.id, "1"), "recovered");
    await third("remove", scope);
    assert.equal(await third("restore", legacy.id, "1"), "legacy");
    await third("remove", scope);
    assert.deepEqual(JSON.parse(await third("list", scope)), []);
    // An unavailable store must not replace the committed revision. Retry after recovery.
    await third("save", scope, "original");
    const page = context.pages().at(-1);
    await page.evaluate(() => {
      window.originalStore = window.indexedDB;
      Object.defineProperty(window, "indexedDB", {
        configurable: true,
        get() {
          throw new DOMException("Blocked", "SecurityError");
        },
      });
    });
    await assert.rejects(third("save", scope, "newer"));
    await page.evaluate(() =>
      Object.defineProperty(window, "indexedDB", { value: window.originalStore }),
    );
    const [previous] = JSON.parse(await second("list", scope));
    assert.equal(previous.revision, 1);
    await third("save", scope, "retry");
    await third("close", scope);
    const [retried] = JSON.parse(await second("list", scope));
    assert.equal(await second("restore", retried.id, String(retried.revision)), "retry");
    await second("remove", scope);
    console.log("Draft isolation, tab close, migration, recovery and retry passed");
  } finally {
    await context.close();
  }
};
