import test from "node:test";
import assert from "node:assert/strict";
import { desktop } from "./fixture.mjs";

test("marketplace and deployment keep their work across main pages", async (t) => {
  const { page, click } = await desktop(t);
  await click("Discover");
  await page.getByRole("heading", { name: "Discover" }).waitFor();
  assert.equal(await page.locator("dialog").count(), 0);
  const market = page.getByLabel("Search marketplace");
  await market.fill("context7");
  await page
    .getByRole("button", { name: /context7/i })
    .first()
    .click();
  const json = page.getByLabel("Collection JSON");
  assert.equal(
    JSON.parse(await json.inputValue()).servers.context7.type,
    "http",
  );
  await click("Deploy & sync");
  const cell = page.getByRole("button", {
    name: "Review · This computer · Home · Codex · Off",
  });
  await cell.click();
  await click("Review 1 destination");
  await page.getByText("Review deployments").waitFor();
  await click("Discover");
  assert.match(await json.inputValue(), /context7/);
  await click("Back");
  assert.equal(await market.inputValue(), "context7");
  await click("Deploy & sync");
  await click("Back to selection");
  assert.equal(
    await page.locator("main table button[aria-pressed=true]").count(),
    1,
  );
  await click("Library");
  await page.locator("aside").getByTitle("Review", { exact: true }).click();
  await click("Manage activation");
  await page.getByRole("button", { name: "Review activation" }).waitFor();
  assert.equal(await page.locator("dialog").count(), 0);
  await click("Review activation");
  await click("Enable collection");
  await page.getByText("Updated Review on This computer.").waitFor();
  await page
    .getByRole("button", {
      name: "Review · This computer · Home · Claude Code · Enabled",
    })
    .waitFor();
  await click("List");
  await page
    .getByRole("button", { name: / · \d+ active/ })
    .first()
    .click();
  await click("Review deactivation");
  await click("Disable collection");
  await page.getByText("No collections are active here.").waitFor();
  await click("Grid");
});

test("library filters support keyboard and pointer selection without native popups", async (t) => {
  const { page } = await desktop(t);
  const scope = page.getByRole("combobox", { name: "Filter by scope" });
  await scope.click();
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  assert.equal(await scope.innerText(), "Home");
  await scope.click();
  await page.getByRole("option", { name: "Sources" }).click();
  assert.equal(await page.locator("main [draggable=true]").count(), 0);
  await scope.click();
  await page.keyboard.press("Escape");
  assert.equal(await scope.innerText(), "Sources");
  await scope.click();
  await page.getByRole("option", { name: "All scopes" }).click();
  await page.getByRole("combobox", { name: "Filter by reader" }).click();
  await page.getByRole("option", { name: "Kiro" }).click();
  assert.equal(await page.locator("main [draggable=true]").count(), 1);
});

test("the window itself never scrolls; only the panes inside it do", async (t) => {
  const { page, click } = await desktop(t);
  // Short enough that the library list overflows its pane.
  await page.setViewportSize({ width: 1100, height: 180 });
  const overflow = () =>
    page.evaluate(
      () =>
        document.scrollingElement.scrollHeight -
        document.scrollingElement.clientHeight,
    );
  assert.equal(await overflow(), 0);
  await click("Deploy & sync");
  await page.getByRole("heading", { name: "Deploy & sync" }).waitFor();
  assert.equal(await overflow(), 0);
});

test("theme changes in Settings follow the system or remember an override", async (t) => {
  const { page } = await desktop(t);
  // System changes arrive as events, so wait for the scheme to settle.
  const theme = (value) =>
    page.waitForFunction(
      (v) => document.documentElement.dataset.theme === v,
      value,
      { timeout: 2000 },
    );
  await page.emulateMedia({ colorScheme: "dark" });
  await theme("dark");
  assert.equal(await page.getByRole("button", { name: /^Theme:/ }).count(), 0);
  await page.getByRole("button", { name: "Settings", exact: true }).click();
  await page.getByRole("button", { name: "Light", exact: true }).click();
  await theme("light");
  await page.getByRole("button", { name: "Dark", exact: true }).click();
  await theme("dark");
  // A chosen scheme ignores the system and survives a restart.
  await page.emulateMedia({ colorScheme: "light" });
  await page.reload();
  await page.locator("main [draggable=true]").first().waitFor();
  await theme("dark");
  await page.getByRole("button", { name: "Settings", exact: true }).click();
  await page.getByRole("button", { name: "System", exact: true }).click();
  await theme("light");
  await page.emulateMedia({ colorScheme: "dark" });
  await theme("dark");
});
