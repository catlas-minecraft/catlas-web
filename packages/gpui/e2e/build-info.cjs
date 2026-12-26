const assert = require("node:assert/strict");

// GPUI paints to canvas, so verify the displayed fields through the clipboard.
module.exports = async function checkBuildInfo(page, edition) {
  const { commit, builtAt } = await page.evaluate(() => window.catlasBuildInfo);
  assert.match(commit, /^(?:[a-f0-9]{40}|Unknown)$/);
  assert.match(builtAt, /^\d{4}-\d\d-\d\d \d\d:\d\d:\d\d UTC$/);
  await page.mouse.click(868, 192);
  await page.waitForFunction(() => window.copied?.startsWith("Build number:"));
  assert.equal(
    await page.evaluate(() => window.copied),
    [
      "Build number: " + commit.slice(0, 8),
      "Commit SHA: " + commit,
      "Built at: " + builtAt,
      "Edition: " + edition,
    ].join("\n"),
  );
};
