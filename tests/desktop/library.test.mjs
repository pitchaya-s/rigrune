import test from "node:test";
import assert from "node:assert/strict";
import { lstatSync } from "node:fs";
import { join } from "node:path";
import { chooseOption, desktop } from "./fixture.mjs";

test("collection merge, divergence and recovery after a lost deployment reply", async (t) => {
  const { page, left, right, click, grid } = await desktop(t);
  await page.locator("aside button").filter({ hasText: "Review" }).click();
  await page.getByRole("button", { name: "Collection actions" }).click();
  await page.getByRole("menuitem", { name: "Share…" }).click();
  await click("Review and share");
  const destination = page.getByRole("combobox", { name: "Destination" });
  await destination.click();
  await page.getByRole("listbox", { name: "Destination" }).waitFor();
  await destination.press("Escape");
  assert.equal(await page.getByRole("listbox").count(), 0);
  assert.equal(await destination.innerText(), "Choose a machine");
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
  await click("Compare");
  await click("Compare now");
  await page.getByText("Everything RigRune can compare").waitFor();
  left.edit("local");
  right.edit("remote");
  await click("Compare again");
  await page.getByText("Changed on both", { exact: true }).waitFor();
  await grid();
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
    for (const dir of [".codex", ".claude"])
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
  await click("Codex");
  await click("Review · This computer · Home · Codex · Off");
  await page
    .locator("main")
    .getByRole("button", { name: "Review", exact: true })
    .click();
  await check();
  await click("Grid");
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
  const { page, click, grid } = await desktop(t);
  const row = page.locator("main [draggable=true]").first();
  await row.click();
  await click("Change resource icon");
  await page.getByLabel("Search icons").fill("React");
  await click("React");
  await row.locator('[data-resource-icon="react"]').waitFor();
  await page.reload();
  await row.locator('[data-resource-icon="react"]').waitFor();
  await grid();
  await click("Review · This computer · Home · Codex · Off");
  await click("Options");
  await page
    .getByText(/^(All \d+ resources|1 resource)$/)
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
  const { page, click, left, grid } = await desktop(t);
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
  await page.getByRole("menuitem", { name: "Change collection icon…" }).click();
  await page.getByLabel("Custom icon color").fill("#335577");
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
  await sidebar("Review").dblclick();
  await page.getByLabel("Rename collection").fill("Work");
  await page.getByLabel("Rename collection").press("Enter");
  await sidebar("Work/Notes").waitFor();
  assert.deepEqual(colors(), { Work: "#335577", "Work/Notes": "#b43579" });
  await grid();
  await page
    .locator('tr[data-group="Work"] th svg[fill="#33557733"]')
    .first()
    .waitFor();
  await sidebar("Work").click();
  await click("Change collection icon");
  await click("Use automatic folder color");
  await click("Apply color");
  await dialog.waitFor({ state: "hidden" });
  assert.deepEqual(colors(), { "Work/Notes": "#b43579" });
  await click("Collection actions");
  await page.getByRole("menuitem", { name: "Delete…" }).click();
  await dialog.getByRole("button", { name: "Delete collection" }).click();
  await dialog.waitFor({ state: "hidden" });
  assert.deepEqual(colors(), {});
});

test("Inbox keeps search, count and actions together at the minimum window width", async (t) => {
  const { page, left, click } = await desktop(t);
  const { catalog, version } = left.execute({ action: "scan" });
  catalog.labels = {};
  left.execute({ action: "save", catalog, version });
  await page.setViewportSize({ width: 980, height: 700 });
  await page.reload();
  await page.getByRole("button", { name: /^Inbox/ }).click();
  const bar = page.locator('header[data-page="library"]');
  const count = bar.getByText("1 resource", { exact: true });
  await count.waitFor();
  const nameBox = await bar
    .getByRole("heading", { name: "Inbox" })
    .boundingBox();
  const pill = await count.boundingBox();
  assert.ok(nameBox.x + nameBox.width <= pill.x);
  assert.ok(
    pill.x + pill.width <= (await bar.getByRole("searchbox").boundingBox()).x,
  );
  const search = bar.getByRole("searchbox");
  const center = async (el) => {
    const { y, height } = await el.boundingBox();
    return y + height / 2;
  };
  const rescan = bar.getByRole("button", { name: "Rescan" });
  const nextAction = () =>
    rescan.evaluate((el) => el.nextElementSibling?.getAttribute("aria-label"));
  // Saving a filter is offered once something is filtered.
  assert.equal(await nextAction(), "New resource");
  await search.fill("a");
  assert.equal(await nextAction(), "Save filter");
  const action = bar.getByText("Save filter", { exact: true });
  assert.ok(Math.abs((await center(action)) - (await center(search))) < 2);
  assert.ok(await bar.evaluate((el) => el.scrollWidth === el.clientWidth));
  await search.fill("");
  const initialWidth = (await search.boundingBox()).width;
  assert.equal(await bar.getByRole("button", { name: /Suggest/ }).count(), 0);
  await page.getByRole("button", { name: "New collection" }).first().click();
  await page.getByRole("button", { name: /^Suggest collections/ }).click();
  await page.getByRole("dialog", { name: "Suggested collections" }).waitFor();
  await page.keyboard.press("Escape");
  await search.fill("unmatched");
  await page.getByText("0 of 1 resource").waitFor();
  assert.equal((await search.boundingBox()).width, initialWidth);
  await page.locator("aside").getByTitle("Review", { exact: true }).click();
  const actions = bar.getByRole("button", { name: "Collection actions" });
  const box = await actions.boundingBox();
  const icon = await bar
    .getByRole("button", { name: "Change collection icon" })
    .boundingBox();
  const title = await bar
    .getByRole("heading", { name: "Review" })
    .boundingBox();
  assert.ok(icon.x + icon.width <= title.x);
  const collectionSearch = await search.boundingBox();
  assert.ok(box.x + box.width <= collectionSearch.x);
  assert.equal(collectionSearch.width, initialWidth);
  assert.equal(await nextAction(), "Deploy Review");
  await page
    .locator("aside")
    .getByTitle("All resources", { exact: true })
    .click();
  assert.equal((await search.boundingBox()).width, initialWidth);
});

test("sidebar sections collapse independently and remember their state", async (t) => {
  const { page, left } = await desktop(t);
  const sidebar = page
    .locator("aside")
    .filter({ has: page.getByRole("navigation", { name: "Main navigation" }) });
  const library = sidebar.getByRole("button", { name: "Library", exact: true });
  const collections = sidebar.getByRole("button", {
    name: "Collections",
    exact: true,
  });
  const resources = sidebar.getByTitle("All resources");
  const review = sidebar.getByTitle("Review", { exact: true });
  await library.click();
  assert.ok(await resources.isHidden());
  assert.ok(await review.isVisible());
  await collections.click();
  assert.ok(await review.isHidden());
  assert.ok(await sidebar.getByTitle("New collection").isVisible());
  await library.press("Enter");
  assert.ok(await resources.isVisible());
  await page.waitForFunction(
    () => localStorage.getItem("sidebar:closed-sections") === '["Collections"]',
  );
  await page.reload();
  await resources.waitFor();
  assert.equal(await collections.getAttribute("aria-expanded"), "false");
  assert.deepEqual(
    left.execute({ action: "preferences" })["sidebar:closed-sections"],
    ["Collections"],
  );
  await collections.click();
  await review.waitFor();
});

test("long collection names stay on one line in navigation and before search", async (t) => {
  const { page, left } = await desktop(t);
  const name = "Shared workspace tools and documentation for web development";
  const { catalog, version } = left.execute({ action: "scan" });
  catalog.groups.push(name);
  left.execute({ action: "save", catalog, version });
  await page.setViewportSize({ width: 980, height: 700 });
  await page.reload();
  const collection = page.locator("aside").getByTitle(name);
  await collection.click();
  const title = page.getByRole("heading", { name, exact: true });
  await title.waitFor();
  for (const label of [collection.locator("span"), title.locator("button")]) {
    assert.ok(
      await label.evaluate(
        (el) =>
          el.scrollWidth > el.clientWidth &&
          getComputedStyle(el).whiteSpace === "nowrap" &&
          getComputedStyle(el).textOverflow === "ellipsis",
      ),
    );
  }
  const heading = await title.boundingBox();
  const search = await page.getByRole("searchbox").boundingBox();
  assert.ok(
    heading.x + heading.width < search.x &&
      heading.y >= search.y &&
      heading.y < search.y + search.height,
  );
});

test("collection icons appear across views and can be reset without losing color", async (t) => {
  const { page, click, left, grid } = await desktop(t);
  const sidebar = (name) =>
    page.locator("aside").getByTitle(name, { exact: true });
  const icons = () =>
    left.execute({ action: "scan" }).catalog.folder_icons ?? {};
  await click("New collection");
  await page.getByLabel("Collection name").fill("Review/Notes");
  await click("Choose icon");
  await page.getByLabel("Search icons").fill("telescope");
  await click("Telescope");
  await click("Create collection");
  const telescope = '[data-collection-icon="lucide:telescope"]';
  await sidebar("Review/Notes").locator(telescope).waitFor();
  await sidebar("Review").click();
  await click("Change collection icon");
  await click("Pink");
  await page.getByLabel("Search icons").fill("React");
  await click("React");
  const react = '[data-collection-icon="react"]';
  await sidebar("Review").locator(react).waitFor();
  await page.reload();
  await sidebar("Review").click();
  const header = page.locator("header:visible");
  const icon = header.locator(react);
  await icon.locator('[style*="mask-image"]').waitFor();
  assert.equal((await icon.boundingBox()).width, 22);
  assert.equal(
    (await sidebar("Review").locator(react).boundingBox()).width,
    17,
  );
  await header.getByRole("heading", { name: "Review" }).click();
  await header.getByLabel("Rename collection").fill("Team");
  await header.getByLabel("Rename collection").press("Enter");
  await sidebar("Team/Notes").locator(telescope).waitFor();
  assert.deepEqual(icons(), {
    Team: "react",
    "Team/Notes": "lucide:telescope",
  });
  await grid();
  await page
    .locator('tr[data-group="Team"] th')
    .locator(react)
    .first()
    .waitFor();
  await sidebar("Team").click({ button: "right" });
  await page.getByRole("menuitem", { name: "Change collection icon…" }).click();
  await click("Automatic");
  await sidebar("Team").locator('svg[fill="#b4357933"]').waitFor();
  assert.deepEqual(icons(), { "Team/Notes": "lucide:telescope" });
  await click("Collection actions");
  await page.getByRole("menuitem", { name: "Delete…" }).click();
  await page
    .getByRole("dialog")
    .getByRole("button", { name: "Delete collection" })
    .click();
  await page.getByRole("dialog").waitFor({ state: "hidden" });
  assert.deepEqual(icons(), {});
});

test("dragging a collection moves its subtree and preserves the active child and references", async (t) => {
  const { page, left } = await desktop(t);
  const { catalog, version } = left.execute({ action: "scan" });
  catalog.groups.push("Review/Notes", "Work", "Other");
  catalog.folder_icons = { "Review/Notes": "react" };
  catalog.folder_colors = { Review: "#335577" };
  catalog.recipes.Other = { includes: ["Review/Notes"], omit: [], filters: [] };
  left.execute({ action: "save", catalog, version });
  await page.reload();
  const nav = page.locator("aside");
  const row = (name) => nav.getByTitle(name, { exact: true });
  const heading = page.locator("header h1");
  const scan = () => left.execute({ action: "scan" }).catalog;
  await row("Review/Notes").click();
  await row("Review").dragTo(row("Review/Notes"));
  assert.deepEqual(scan().groups.sort(), catalog.groups.sort());
  await row("Review").dragTo(row("Work"));
  await row("Work/Review/Notes").waitFor();
  assert.equal(await heading.innerText(), "Work/Review/Notes");
  const moved = scan();
  assert.deepEqual(moved.folder_icons, { "Work/Review/Notes": "react" });
  assert.deepEqual(moved.folder_colors, { "Work/Review": "#335577" });
  assert.deepEqual(moved.recipes.Other.includes, ["Work/Review/Notes"]);
  assert.deepEqual(Object.values(moved.labels)[0].groups, ["Work/Review"]);
  await row("Work/Review/Notes").dblclick();
  const input = nav.getByLabel("Rename collection");
  assert.equal(await input.inputValue(), "Notes");
  await input.fill("Canceled");
  await input.press("Escape");
  await row("Work/Review/Notes").waitFor();
  await heading.click();
  await page.getByLabel("Rename collection").fill("Ideas");
  await page.getByLabel("Rename collection").press("Enter");
  await row("Work/Review/Ideas").waitFor();
  await row("Work/Review").dragTo(nav.locator("h3").last());
  await row("Review/Ideas").waitFor();
  assert.equal(await heading.innerText(), "Review/Ideas");
  assert.deepEqual(scan().recipes.Other.includes, ["Review/Ideas"]);
});

test("collection drops reject name collisions and resource drops still add membership", async (t) => {
  const { page, left } = await desktop(t);
  const { catalog, version } = left.execute({ action: "scan" });
  catalog.groups.push("Team", "Team/Review");
  left.execute({ action: "save", catalog, version });
  await page.reload();
  const row = (name) => page.locator("aside").getByTitle(name, { exact: true });
  await row("Review").dragTo(row("Team"));
  await page.getByRole("alert").filter({ hasText: "already exists" }).waitFor();
  assert.equal(left.execute({ action: "scan" }).version, version + 1);
  await page
    .locator("main [draggable=true]")
    .first()
    .dragTo(row("Team/Review"));
  await row("Team/Review").getByText("1", { exact: true }).waitFor();
  assert.deepEqual(
    Object.values(left.execute({ action: "scan" }).catalog.labels)[0].groups,
    ["Review", "Team/Review"],
  );
});

test("resource deletion remembers confirmation only on delete and supports undo", async (t) => {
  const { page, left, click } = await desktop(t);
  const row = page.locator("main [draggable=true]").first();
  await row.click({ button: "right" });
  await page.getByRole("menuitem", { name: "Delete resource" }).click();
  const dialog = page.getByRole("dialog", { name: /^Delete / });
  await dialog.getByText("Entire skill folder", { exact: false }).waitFor();
  await dialog.getByLabel("Never show again").check();
  await click("Cancel");
  assert.equal(left.execute({ action: "scan" }).inventory.items.length, 1);
  await row.click();
  await click("More actions");
  await page.getByRole("menuitem", { name: "Delete resource" }).click();
  assert.equal(await dialog.getByLabel("Never show again").isChecked(), false);
  await dialog.getByLabel("Never show again").check();
  await dialog.getByRole("button", { name: "Delete", exact: true }).click();
  await page.getByText("Resource deleted", { exact: true }).waitFor();
  assert.equal(left.execute({ action: "scan" }).inventory.items.length, 0);
  await click("Undo");
  await row.waitFor();
  await page.waitForFunction(
    () => localStorage.getItem("library:confirm-delete") === "false",
  );
  await page.reload();
  await row.locator("input[type=checkbox]").check();
  await click("Delete");
  await page.getByText("Resource deleted", { exact: true }).waitFor();
  assert.equal(await dialog.count(), 0);
  await click("History");
  await click("Restore");
  await row.waitFor();
  assert.equal(left.execute({ action: "scan" }).inventory.items.length, 1);
  await click("Settings");
  await click("Interface");
  const confirmation = page.getByRole("switch", {
    name: "Confirm resource deletion",
  });
  assert.equal(await confirmation.getAttribute("aria-checked"), "false");
  await confirmation.click();
  await click("Back");
  await row.locator("input[type=checkbox]").check();
  await click("Delete");
  await dialog.waitFor();
  await click("Cancel");
});

test("blocked deletions show the reason without repeated error prefixes", async (t) => {
  const { page, click } = await desktop(t);
  const reason =
    "Remove deployments using config.toml or its file before deleting it.";
  await page.evaluate((reason) => {
    const invoke = window.__TAURI_INTERNALS__.invoke;
    window.__TAURI_INTERNALS__.invoke = async (cmd, params) => {
      if (params.request.action === "deleteresources")
        throw new Error("Error: " + reason);
      return invoke(cmd, params);
    };
  }, reason);
  await page.locator("main [draggable=true]").first().click();
  await click("More actions");
  await page.getByRole("menuitem", { name: "Delete resource" }).click();
  const alert = page.getByRole("alert").filter({ hasText: reason });
  await alert.waitFor();
  assert.equal((await alert.innerText()).trim(), reason);
});

test("deployment details group harness logos by collection and destination", async (t) => {
  const { page, left, click } = await desktop(t);
  const harnesses = ["Codex", "Gemini CLI", "OpenCode", "Claude Code"];
  for (const { harness, project } of [
    ...harnesses.map((harness) => ({ harness, project: null })),
    { harness: "Codex", project: left.project },
  ]) {
    const request = {
      action: "switch",
      target: { group: "Review", harness, project },
      enable: true,
    };
    left.execute({ ...request, review: left.execute(request).review });
  }
  await click("Rescan");
  await page.locator("main [draggable=true]").first().click();
  const rows = page
    .getByRole("list", { name: "Deployed through" })
    .getByRole("listitem");
  const home = rows.filter({ has: page.getByText("Home", { exact: true }) });
  await home.waitFor();
  assert.equal(await rows.count(), 2);
  assert.equal(await rows.filter({ hasText: /Included|Direct/ }).count(), 0);
  const project = rows.filter({
    has: page.getByTitle(left.project, { exact: true }),
  });
  await project.getByRole("img", { name: "Codex", exact: true }).waitFor();
  await home.getByText("Review", { exact: true }).waitFor();
  for (const name of harnesses)
    assert.equal(await home.getByRole("img", { name, exact: true }).count(), 1);
  await page.locator("aside").getByTitle("Review", { exact: true }).click();
  const active = page.getByRole("button", { name: "Deployed", exact: true });
  await active.locator("svg.lucide-layout-grid").waitFor();
  assert.equal(await active.innerText(), "Deployed");
  assert.equal(
    await page
      .locator("main")
      .getByRole("button", { name: /\d+ resources?$/ })
      .count(),
    0,
  );
  for (const name of harnesses)
    assert.ok((await active.getAttribute("title")).includes(name));
  await active.click();
  const field = page.getByRole("combobox", { name: "Harness" });
  await field.click();
  await page
    .getByRole("option", { name: "GitHub Copilot", exact: true })
    .click();
  const icon = await field.locator(":scope > span[aria-hidden]").boundingBox();
  const label = await field
    .getByText("GitHub Copilot", { exact: true })
    .boundingBox();
  assert.ok(icon.width <= 24 && label.x - icon.x - icon.width <= 12);
});
