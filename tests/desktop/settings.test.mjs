import test from "node:test";
import assert from "node:assert/strict";
import { mkdirSync } from "node:fs";
import { join } from "node:path";
import { desktop } from "./fixture.mjs";

test("device preferences update the library and editor across reloads", async (t) => {
  const { page, click } = await desktop(t);
  await page.setViewportSize({ width: 980, height: 630 });
  const row = page.locator("main [draggable=true]").first();
  const height = (await row.boundingBox()).height;
  const search = page.getByRole("searchbox");
  await search.focus();
  await page.keyboard.press("Control+,");
  assert.equal(await page.locator("dialog").count(), 0);
  assert.equal(await page.locator("main:visible").count(), 1);
  await click("Dark");
  await click("Teal");
  const toggle = (name) => page.getByRole("switch", { name }).click();
  await toggle("Reduce motion");
  await click("Interface");
  await toggle("Compact library");
  await toggle("Details panel");
  await toggle("Sidebar counts");
  await click("Editor");
  await click("16 px");
  await click("Reset panel");
  assert.equal(
    await page
      .getByRole("button", { name: "14 px" })
      .getAttribute("aria-pressed"),
    "true",
  );
  await click("18 px");
  await toggle("Wrap long lines");
  await page.keyboard.press("Escape");
  await page.locator('[data-page="settings"]').waitFor({ state: "hidden" });
  await page.waitForFunction(() => document.activeElement.type === "search");
  await page.reload();
  await row.waitFor();
  assert.ok((await row.boundingBox()).height < height);
  assert.equal(await page.locator("aside small").count(), 0);
  assert.equal(
    await page
      .getByRole("button", { name: "Details panel" })
      .getAttribute("aria-pressed"),
    "false",
  );
  assert.equal(
    await page
      .locator(
        'html[data-theme="dark"][data-accent="Teal"][data-reduce-motion]',
      )
      .count(),
    1,
  );
  await row.click();
  await click("Inspect file");
  const editor = page.locator(".cm-content");
  await editor.waitFor();
  assert.equal(
    await editor.evaluate((e) => getComputedStyle(e).fontSize),
    "18px",
  );
  assert.equal(
    await editor.evaluate((e) => getComputedStyle(e).whiteSpace),
    "pre",
  );
});

test("workspace preferences stay synchronized with open pages and legacy choices", async (t) => {
  const { page, click } = await desktop(t);
  await page.evaluate(() => localStorage.setItem("discover:sort", "publisher"));
  await page.reload();
  await click("Discover");
  await click("List");
  await click("Deploy & sync");
  await click("Settings");
  await click("Workspace");
  const views = page
    .locator('[data-page="settings"]')
    .getByRole("group", { name: /layout$/ });
  assert.equal(
    await views
      .first()
      .getByRole("button", { name: "List" })
      .getAttribute("aria-pressed"),
    "true",
  );
  assert.equal(await page.getByLabel("Sort results").inputValue(), "publisher");
  await views.first().getByRole("button", { name: "Grid" }).click();
  await views.last().getByRole("button", { name: "List" }).click();
  await page.getByLabel("Sort results").selectOption("name");
  await click("Back");
  const pressed = page
    .locator("main:visible")
    .getByRole("button", { pressed: true });
  await pressed.filter({ hasText: "List" }).waitFor();
  await click("Discover");
  await pressed.filter({ hasText: "Grid" }).waitFor();
  assert.equal(
    await page.evaluate(() => localStorage.getItem("discover:sort")),
    "name",
  );
});

test("projects, resource folders and home mappings only change the selected machine", async (t) => {
  const { page, click, left, right } = await desktop(t);
  const catalog = (station) => station.execute({ action: "scan" }).catalog;
  const before = catalog(left);
  const extra = join(right.home, "extra");
  mkdirSync(extra);
  await click("Settings");
  await click("Machines");
  await click("lab");
  await page.getByRole("button", { name: "Machine: lab" }).waitFor();
  await click("Add folder");
  const settings = page.locator('[data-page="settings"]');
  await settings.getByLabel("Folder path").fill("~/extra/");
  await settings.getByRole("button", { name: "Add folder" }).click();
  await settings.getByText("~/extra", { exact: true }).waitFor();
  assert.deepEqual(catalog(right).sources, [extra]);
  await click("Stop indexing ~/extra");
  await click("Projects");
  await page.getByLabel("Project path").fill("~/extra");
  await click("Add project");
  await settings.getByText("~/extra", { exact: true }).waitFor();
  assert.ok(catalog(right).projects.includes(extra));
  await click("Stop indexing ~/extra");
  await click("Home directories");
  await page.getByLabel("Default directory").selectOption(".codex");
  await page.getByLabel("Custom directory").fill("~/extra");
  await click("Use custom directory");
  await settings.getByText(/Custom home directories · 1/).waitFor();
  assert.equal(catalog(right).roots[".codex"], extra);
  await click("Use default");
  await settings.getByText(/Custom home directories · 0/).waitFor();
  assert.deepEqual(catalog(right).roots, {});
  assert.deepEqual(catalog(right).projects, [right.project]);
  assert.deepEqual(catalog(right).sources, []);
  assert.deepEqual(catalog(left), before);
});

test("removing the filtered project restores the all-scopes library", async (t) => {
  const { page, click } = await desktop(t);
  const scope = page.getByRole("combobox", { name: "Filter by scope" });
  await scope.click();
  await page.getByRole("option", { name: "~/project" }).click();
  await click("Settings");
  await click("Projects");
  await click("Stop indexing ~/project");
  await click("Back");
  assert.equal(await scope.innerText(), "All scopes");
  await page.locator("main [draggable=true]").first().waitFor();
});

test("the workspace and settings sidebars follow the same theme", async (t) => {
  const { page, click } = await desktop(t);
  const sidebar = page.locator("aside:visible");
  const background = () =>
    sidebar.evaluate((el) => getComputedStyle(el).backgroundColor);
  await page.emulateMedia({ colorScheme: "light" });
  await page.waitForSelector('html[data-theme="light"]');
  const light = await background();
  await click("Settings");
  assert.equal(await background(), light);
  await click("Dark");
  const dark = await background();
  assert.notEqual(dark, light);
  await click("Back");
  assert.equal(await background(), dark);
  await click("Theme: Dark");
  assert.equal(await background(), light);
});
