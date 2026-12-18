import test from "node:test";
import assert from "node:assert/strict";
import { lstatSync } from "node:fs";
import { join } from "node:path";
import { chooseOption, desktop } from "./fixture.mjs";

test("collection merge, divergence and recovery after a lost deployment reply", async (t) => {
  const { page, left, right, click } = await desktop(t);
  await page.locator("aside button").filter({ hasText: "Review" }).click();
  await page.getByTitle("Share collection").click();
  await click("Review and share");
  const destination = page.getByRole("combobox", { name: "Destination" });
  await destination.click();
  await page.getByRole("listbox", { name: "Destination" }).waitFor();
  await destination.press("Escape");
  assert.equal(await page.getByRole("listbox").count(), 0);
  assert.equal(await destination.innerText(), "This computer");
  await destination.press("End");
  await destination.press("Enter");
  await destination.getByText("lab", { exact: true }).waitFor();
  await click("Review merge on lab");
  await page.getByText(/Reuse Skill:alpha/).waitFor();
  await click("Merge collection");
  await page.getByText(/Added Review to lab/).waitFor();
  await click("Close");
  assert.equal(right.execute({ action: "scan" }).inventory.items.length, 1);

  await click("Deploy & sync");
  await click("Connect lab");
  await click("Compare");
  await click("Compare now");
  await page.getByText("In sync", { exact: true }).waitFor();
  left.edit("local");
  right.edit("remote");
  await click("Compare now");
  await page.getByText("Conflict", { exact: true }).waitFor();
  await click("Deploy");
  for (const machine of ["This computer", "lab"]) {
    await click(machine + " · ~/project");
    for (const harness of ["Codex", "Claude Code"])
      await click(["Review", machine, "~/project", harness, "Off"].join(" · "));
  }
  await click("Review 4 destinations");
  await click("Apply to 2 machines");
  await page.getByText("Applied", { exact: true }).waitFor();
  await page.getByText(/Unconfirmed.*Dropped response/).waitFor();
  await click("Machines");
  await page.getByRole("button", { name: /Check outcome/ }).click();
  await page.getByText(/lab: Applied/).waitFor();
  assert.equal(
    await page.getByRole("button", { name: /Check outcome/ }).count(),
    0,
  );
  for (const { project, execute } of [left, right]) {
    assert.equal(execute({ action: "scan" }).history.events.length, 1);
    for (const dir of [".agents", ".claude"])
      assert(lstatSync(join(project, dir, "skills/alpha")).isSymbolicLink());
  }
});

test("library and deployment controls pass automated accessibility checks", async (t) => {
  const { page, click } = await desktop(t);
  const check = async () => {
    const issues = await page.evaluate(async () => {
      // Let colour changes and entrances settle before auditing. Spinners
      // never finish, so skip them.
      await Promise.all(
        document
          .getAnimations()
          .filter((a) => a.effect?.getComputedTiming().endTime !== Infinity)
          .map((a) => a.finished.catch(() => {})),
      );
      const result = await window.axe.run(document, {
        runOnly: { type: "tag", values: ["wcag2a", "wcag2aa", "wcag21aa"] },
      });
      return result.violations.map((v) => [v.id, v.nodes[0].failureSummary]);
    });
    assert.deepEqual(issues, []);
  };
  await check();
  await click("Discover");
  await check();
  await page.getByRole("button", { name: /^All resources/ }).click();
  await page.emulateMedia({ colorScheme: "dark" });
  await check();
  await click("Deploy & sync");
  await check();
  await click("Machines");
  await check();
  await click("Usage & accounts");
  await check();
  await click("Accounts");
  await check();
  await page.emulateMedia({ colorScheme: "light" });
  await check();
  await click("Settings");
  for (const panel of ["Appearance", "Interface", "Harnesses", "Workspace"]) {
    await click(panel);
    await check();
  }
});

test("resource icons persist across reloads, appear in deployment and reset to automatic", async (t) => {
  const { page, click } = await desktop(t);
  const row = page.locator("main [draggable=true]").first();
  await row.click();
  await click("Change resource icon");
  await page.getByLabel("Search icons").fill("React");
  await click("React");
  await row.locator('[data-resource-icon="react"]').waitFor();
  await page.reload();
  await row.locator('[data-resource-icon="react"]').waitFor();
  await click("Deploy & sync");
  await click("Review · This computer · Home · Codex · Off");
  await click("Options");
  await page
    .getByText(/Customize members/)
    .first()
    .click();
  await page
    .locator('details label [data-resource-icon="react"]')
    .first()
    .waitFor();
  await page.locator("aside").getByTitle("Review", { exact: true }).click();
  await row.click();
  await click("Change resource icon");
  await click("Automatic");
  await row.locator('[data-resource-icon="skill"]').waitFor();
  await click("Discover");
  await page.locator('[data-resource-icon="figma"]').first().waitFor();
});

test("the icon picker pages and filters local library artwork", async (t) => {
  const { page, click } = await desktop(t);
  const row = page.locator("main [draggable=true]").first();
  await row.click();
  await click("Change resource icon");
  await click("Next icons");
  await page.getByRole("button", { name: "Previous icons" }).click();
  await chooseOption(page, "Icon library", "Lobe");
  await page.getByLabel("Search icons").fill("Claude color");
  await click("Claude color");
  const image = row.locator('[data-resource-icon="claude-color"] img');
  await image.waitFor();
  assert(
    await image.evaluate(async (img) => {
      await img.decode();
      return img.naturalWidth > 0;
    }),
  );
  await click("Change resource icon");
  await chooseOption(page, "Icon library", "Lucide");
  await page.getByLabel("Search icons").fill("telescope");
  await click("Telescope");
  await row
    .locator('[data-resource-icon="lucide:telescope"] [style*="mask-image"]')
    .waitFor();
});

test("collection folder colors persist, follow nested renames, and reset independently", async (t) => {
  const { page, click, left } = await desktop(t);
  const sidebar = (name) =>
    page.locator("aside").getByTitle(name, { exact: true });
  const dialog = page.locator("dialog");
  const colors = () =>
    left.execute({ action: "scan" }).catalog.folder_colors ?? {};
  await click("New collection");
  await page.getByLabel("Collection name").fill("Review/Notes");
  await click("Pink");
  await click("Create collection");
  await sidebar("Review/Notes").waitFor();
  await sidebar("Review").click({ button: "right" });
  await page.getByRole("menuitem", { name: "Folder color…" }).click();
  await page.getByLabel("Custom folder color").fill("#335577");
  await click("Apply color");
  await dialog.waitFor({ state: "hidden" });
  assert.deepEqual(colors(), { Review: "#335577", "Review/Notes": "#b43579" });
  await page.reload();
  await sidebar("Review").click();
  assert.equal(
    await sidebar("Review")
      .locator("svg")
      .evaluate((el) => getComputedStyle(el).color),
    "rgb(51, 85, 119)",
  );
  await click("Rename collection");
  await dialog.getByRole("textbox").fill("Work");
  await click("Rename");
  await sidebar("Work/Notes").waitFor();
  assert.deepEqual(colors(), { Work: "#335577", "Work/Notes": "#b43579" });
  await click("Deploy & sync");
  await page
    .locator('tr[data-group="Work"] th svg[fill="#33557733"]')
    .first()
    .waitFor();
  await sidebar("Work").click();
  await click("Change folder color");
  await click("Use automatic folder color");
  await click("Apply color");
  await dialog.waitFor({ state: "hidden" });
  assert.deepEqual(colors(), { "Work/Notes": "#b43579" });
  await click("Delete collection");
  await dialog.getByRole("button", { name: "Delete collection" }).click();
  await dialog.waitFor({ state: "hidden" });
  assert.deepEqual(colors(), {});
});
