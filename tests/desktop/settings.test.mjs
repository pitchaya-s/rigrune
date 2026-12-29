import test from "node:test";
import assert from "node:assert/strict";
import {
  mkdirSync,
  readlinkSync,
  writeFileSync,
  lstatSync,
  readFileSync,
} from "node:fs";
import { join } from "node:path";
import { chooseOption, desktop } from "./fixture.mjs";

// Buttons inside a labelled group, such as Theme or Motion in Appearance.
const chooser = (page) => (group, name) =>
  page
    .getByRole("group", { name: group })
    .getByRole("button", { name, exact: true })
    .click();

test("device preferences update the library and editor across reloads", async (t) => {
  const { page, click, go } = await desktop(t);
  const choose = chooser(page);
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
  await choose("Motion", "Off");
  await click("Interface");
  await toggle("Compact library");
  await toggle("Details panel");
  await toggle("Sidebar counts");
  await click("Editor");
  await click("16 px");
  await click("Restore defaults");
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
      .locator('html[data-theme="dark"][data-accent="Teal"][data-motion="off"]')
      .count(),
    1,
  );
  await row.click();
  await click("Edit file");
  const pane = page.getByRole("complementary", { name: "File editor" });
  const editor = pane.locator(".cm-content");
  await pane.getByText(/SKILL.md/).waitFor();
  await click("Full screen");
  assert.equal((await pane.boundingBox()).width, page.viewportSize().width);
  await click("Exit full screen");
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
  const { page, click, go } = await desktop(t);
  await page.evaluate(() => localStorage.setItem("discover:sort", "publisher"));
  await page.reload();
  await click("Discover");
  await click("List");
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
  assert.equal(
    await page.getByRole("combobox", { name: "Sort results" }).innerText(),
    "Publisher A–Z",
  );
  await views.first().getByRole("button", { name: "Grid" }).click();
  await chooseOption(page, "Sort results", "Name A–Z");
  await page.keyboard.press("Escape");
  const pressed = page
    .locator("main:visible")
    .getByRole("button", { pressed: true });
  await pressed.filter({ hasText: "Grid" }).waitFor();
  assert.equal(
    await page.evaluate(() => localStorage.getItem("discover:sort")),
    "name",
  );
});

test("projects, resource folders and home mappings only change the selected machine", async (t) => {
  const { page, click, go, left, right } = await desktop(t);
  const catalog = (station) => station.execute({ action: "scan" }).catalog;
  const before = catalog(left);
  const extra = join(right.home, "extra");
  mkdirSync(extra);
  await click("Settings");
  await click("Machines");
  await click("lab");
  await page.getByRole("button", { name: "Machine: lab" }).waitFor();
  await click("Settings");
  await click("Resource folders");
  const settings = page.locator('[data-page="settings"]');
  await settings.getByLabel("Folder path").fill("~/extra/");
  await settings.getByRole("button", { name: "Add folder" }).click();
  await settings.getByText("~/extra", { exact: true }).waitFor();
  assert.deepEqual(catalog(right).sources, [extra]);
  await click("Remove ~/extra");
  await click("Projects");
  await page.getByLabel("Project path").fill("~/extra");
  await click("Add project");
  await settings.getByText("~/extra", { exact: true }).waitFor();
  assert.ok(catalog(right).projects.includes(extra));
  await click("Remove ~/extra");
  await click("Home directories");
  await chooseOption(page, "Default directory", "~/.codex");
  await page.getByLabel("Custom directory").fill("~/extra");
  await click("Use custom directory");
  await settings.getByText(/Custom home directories\s*1/).waitFor();
  assert.equal(catalog(right).roots[".codex"], extra);
  await click("Use default");
  await settings
    .getByText("All harnesses use their default directories.")
    .waitFor();
  assert.deepEqual(catalog(right).roots, {});
  assert.deepEqual(catalog(right).projects, [right.project]);
  assert.deepEqual(catalog(right).sources, []);
  assert.deepEqual(catalog(left), before);
});

test("removing the filtered project restores the all-scopes library", async (t) => {
  const { page, click, go } = await desktop(t);
  const scope = page.getByRole("combobox", { name: "Filter by scope" });
  await scope.click();
  await page.getByRole("option", { name: "~/project" }).click();
  await click("Settings");
  await click("Projects");
  await click("Remove ~/project");
  // Settings stay open while they save.
  await page.getByLabel("Remove ~/project").waitFor({ state: "detached" });
  await page.keyboard.press("Escape");
  assert.equal(await scope.innerText(), "Scope");
  await page.locator("main [draggable=true]").first().waitFor();
});

test("the workspace and settings sidebars follow the same theme", async (t) => {
  const { page, click, go } = await desktop(t);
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
  await page.keyboard.press("Escape");
  assert.equal(await background(), dark);
  await click("Settings");
  await chooser(page)("Theme", "System");
  await page.keyboard.press("Escape");
  assert.equal(await background(), light);
});

test("motion levels keep spinners turning and System follows the desktop", async (t) => {
  const { page, click, go } = await desktop(t);
  const choose = chooser(page);
  const level = () =>
    page.evaluate(() => document.documentElement.dataset.motion);
  // A loading icon, and a button whose hover colour would fade.
  const motion = () =>
    page.evaluate(() => {
      const icon = document.querySelector("main svg");
      icon.classList.add("animate-spin");
      const spin = getComputedStyle(icon).animationIterationCount;
      icon.classList.remove("animate-spin");
      const fade = getComputedStyle(document.querySelector("main button"));
      return { spin, fade: fade.transitionDuration.split(",")[0] };
    });
  assert.equal(await level(), "full");
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.waitForFunction(
    () => document.documentElement.dataset.motion === "off",
  );
  assert.deepEqual(await motion(), { spin: "infinite", fade: "1e-05s" });
  await click("Settings");
  await choose("Motion", "Subtle");
  assert.equal(await level(), "subtle");
  await choose("Motion", "Full");
  assert.equal(await level(), "full");
  const dialog = page.locator("dialog[open]");
  await page.keyboard.press("Escape");
  await click("New collection");
  assert.equal(
    await dialog.evaluate((d) => getComputedStyle(d).animationName),
    "dialog-rise",
  );
  await page.keyboard.press("Escape");
  await click("Settings");
  await choose("Motion", "Off");
  await page.keyboard.press("Escape");
  assert.deepEqual(await motion(), { spin: "infinite", fade: "1e-05s" });
  await page.reload();
  await page.getByRole("button", { name: "Rescan" }).waitFor();
  assert.equal(await level(), "off");
});

test("harness selection and order persist across Readers, filters and Deploy", async (t) => {
  const { page, click, go, left, grid } = await desktop(t);
  const shared = join(left.home, ".agents/skills/shared");
  mkdirSync(shared, { recursive: true });
  writeFileSync(join(shared, "SKILL.md"), "example");
  await click("Rescan");
  await page
    .locator("main [draggable=true]")
    .filter({ hasText: "shared" })
    .waitFor();
  await grid();
  await click("Review · This computer · Home · Codex · Off");
  await click("Review 1 destination");
  await page.getByRole("heading", { name: "Review changes" }).waitFor();
  await click("Settings");
  await click("Harnesses");
  await click("Show only Kilo Code");
  const toggle = (name) => page.getByRole("switch", { name, exact: true });
  assert.equal(await toggle("Kilo Code").isDisabled(), true);
  await toggle("Antigravity").click();
  await toggle("Grok").click();
  await click("Move Grok up");
  await page.keyboard.press("Escape");
  const columns = () =>
    page
      .locator("table:not(.table-fixed) thead th[data-harness]")
      .evaluateAll((els) => els.map((el) => el.dataset.harness));
  assert.deepEqual(await columns(), ["Antigravity", "Grok", "Kilo Code"]);
  assert.equal(
    await page.getByRole("heading", { name: "Review changes" }).count(),
    0,
  );
  await go("Library", "All resources");
  await page.reload();
  await page
    .locator('main [draggable=true] [title="Antigravity, Grok, Kilo Code"]')
    .waitFor();
  assert.equal(await page.locator("main [draggable=true]").count(), 1);
  await page.getByRole("combobox", { name: "Filter by harness" }).click();
  assert.deepEqual(await page.getByRole("option").allTextContents(), [
    "All harnesses",
    "Antigravity",
    "Grok",
    "Kilo Code",
  ]);
  await page.getByRole("option", { name: "Grok" }).click();
  await click("Settings");
  await click("Harnesses");
  await toggle("Grok").click();
  await page.keyboard.press("Escape");
  assert.equal(
    await page.getByRole("combobox", { name: "Filter by harness" }).innerText(),
    "Harness",
  );
  await grid();
  assert.deepEqual(await columns(), ["Antigravity", "Kilo Code"]);
  await click("Settings");
  await click("Harnesses");
  await click("Restore defaults");
  await page.keyboard.press("Escape");
  assert.deepEqual(await columns(), [
    "Codex",
    "Claude Code",
    "OpenCode",
    "Cursor",
    "GitHub Copilot",
    "Antigravity",
    "Gemini CLI",
    "Kiro",
    "Kilo Code",
    "Grok",
  ]);
});

test("hiding a harness leaves its deployments in place", async (t) => {
  const { page, click, go, left } = await desktop(t);
  await click("Settings");
  await click("Harnesses");
  await click("Show only Grok");
  await page.getByRole("switch", { name: "Kiro" }).click();
  await page.keyboard.press("Escape");
  await page.locator("aside").getByTitle("Review", { exact: true }).click();
  await click("Deploy Review");
  const harness = page.getByRole("combobox", { name: "Harness" });
  await harness.click();
  assert.deepEqual(await page.getByRole("option").allTextContents(), [
    "Kiro",
    "Grok",
  ]);
  await page.getByRole("option", { name: "Grok" }).click();
  await click("Review deployment");
  await click("Deploy to Grok");
  await page.getByText("Deployed Review to Grok.").waitFor();
  const link = join(left.home, ".grok/skills/alpha");
  const source = readlinkSync(link);
  const assignments = () => left.execute({ action: "scan" }).assignments;
  const before = assignments();
  assert.equal(before[0].target.harness, "Grok");
  await click("Settings");
  await click("Harnesses");
  await click("Show only Kiro");
  await page.keyboard.press("Escape");
  await page.getByText("Nothing is deployed here.").waitFor();
  assert.equal(readlinkSync(link), source);
  assert.deepEqual(assignments(), before);
  await click("Settings");
  await click("Harnesses");
  await click("Show all");
  await page.keyboard.press("Escape");
  await click("Review · This computer · Home · Grok · On");
});

test("deployment method is machine-local and copies update only after review", async (t) => {
  const { page, click, go, left, right, grid } = await desktop(t);
  await click("Settings");
  await click("Deployment");
  const method = (name) => page.getByRole("button", { name, exact: true });
  assert.equal(await method("Live link").getAttribute("aria-pressed"), "true");
  await click("Copy");
  await page.getByRole("button", { name: "Copy", pressed: true }).waitFor();
  assert.equal(
    right.execute({ action: "scan" }).catalog.copy_deployments,
    false,
  );
  await page.keyboard.press("Escape");
  await page.reload();
  await grid();
  const cell = "Review · This computer · Home · Claude Code · ";
  await click(cell + "Off");
  await click("Review 1 destination");
  await page
    .getByRole("list", { name: "Planned changes" })
    .getByText("Copy", { exact: true })
    .waitFor();
  await click("Apply changes");
  await page.getByText(/^Applied 1 change\./).waitFor();
  const folder = join(left.home, ".claude/skills/alpha");
  assert.ok(lstatSync(folder).isDirectory());
  left.edit("Changed");
  const installed = () => readFileSync(join(folder, "SKILL.md"), "utf8");
  assert.equal(installed(), "Example");
  await page.reload();
  await page.locator("aside").getByTitle("Review", { exact: true }).click();
  await click("Deployed");
  await click("Review update");
  await page
    .getByRole("list", { name: "Planned changes" })
    .getByText("Update copy", { exact: true })
    .waitFor();
  assert.equal(installed(), "Example");
  await click("Update Claude Code");
  await method(cell + "On").waitFor();
  assert.equal(installed(), "Changed");
});

test("settings match workspace spacing and opens Add machine in a dialog", async (t) => {
  const { page, click, go } = await desktop(t);
  const sidebar = page.locator("aside:visible");
  const sidebarWidth = async () => (await sidebar.boundingBox()).width;
  const width = await sidebarWidth();
  const heading = page.locator("main:visible h1");
  // Compare layout height independently of the page transition transform.
  const barHeight = () =>
    page
      .locator("main:visible header")
      .evaluate((header) => header.offsetHeight);
  const height = await barHeight();
  await click("Settings");
  assert.equal(await sidebarWidth(), width);
  assert.equal(await barHeight(), height);
  await click("Machines");
  const dialog = page.getByRole("dialog", { name: "Add machine" });
  await click("Add machine");
  const input = dialog.getByLabel("Address");
  await input.fill("lab");
  await dialog.getByRole("alert").waitFor();
  await page.keyboard.press("Escape");
  await dialog.waitFor({ state: "hidden" });
  await heading.getByText("Machines").waitFor();
  assert.equal(await page.locator("button:focus").innerText(), "Add machine");
  await click("Add machine");
  await input.fill("staging");
  await click("Connect and switch");
  await page.getByRole("button", { name: "Machine: staging" }).waitFor();
  await dialog.waitFor({ state: "hidden" });
});

test("Add machine lives in Machines and the machine picker, not in Deploy or Compare", async (t) => {
  const { page, click, go } = await desktop(t);
  const dialog = page.getByRole("dialog", { name: "Add machine" });
  const add = page.locator("main:visible").getByRole("button", {
    name: "Add machine",
    exact: true,
  });
  await click("Machine: This computer");
  await click("Add machine");
  await dialog.getByRole("button", { name: "Cancel" }).click();
  for (const place of ["Home", "Compare machines"]) {
    await go("Deploy", place);
    assert.equal(await add.count(), 0);
  }
  await go("Deploy", "Machines");
  await add.click();
  await dialog.getByLabel("Address").fill("staging");
  await dialog.getByRole("button", { name: "Connect", exact: true }).click();
  await dialog.waitFor({ state: "hidden" });
  await page
    .locator("main:visible section:visible")
    .getByText("staging", { exact: true })
    .waitFor();
  await page.getByRole("button", { name: "Machine: This computer" }).waitFor();
});

test("Add machine confirms a new host key, installs RigRune and pairs with a code", async (t) => {
  const { page, click, go, setups } = await desktop(t);
  await page.evaluate(() => {
    const invoke = window.__TAURI_INTERNALS__.invoke;
    window.__TAURI_INTERNALS__.invoke = (command, params) =>
      params.request.operation === "probe"
        ? Promise.resolve({
            alias: "build",
            address: params.request.address,
            fingerprint: "SHA256:k3yPr1nt",
            keyType: "ED25519",
            installed: false,
            version: null,
            current: "1.0.0",
            install: "cargo install rigrune",
          })
        : invoke(command, params);
  });
  const dialog = page.getByRole("dialog", { name: "Add machine" });
  await click("Machine: This computer");
  await click("Add machine");
  await dialog.getByLabel("Address").fill("dev@build:2222");
  await dialog.getByRole("button", { name: "Connect and switch" }).click();
  await dialog.getByText("SHA256:k3yPr1nt").waitFor();
  await dialog.getByText("RigRune isn’t installed").waitFor();
  // Going back forgets the check; checking again shows the same review.
  await dialog.getByRole("button", { name: "Back" }).click();
  await dialog.getByRole("button", { name: "Connect and switch" }).click();
  await dialog.getByRole("button", { name: "Install and connect" }).click();
  await dialog.waitFor({ state: "hidden" });
  await page.getByRole("button", { name: "Machine: build" }).waitFor();
  assert.deepEqual(
    setups.map((s) => [s.operation, s.alias ?? s.address, s.fingerprint]),
    [
      ["forget", "build", undefined],
      ["install", "build", "SHA256:k3yPr1nt"],
      ["connect", "build", "SHA256:k3yPr1nt"],
    ],
  );

  setups.length = 0;
  await click("Machine: build");
  await click("Add machine");
  await dialog.getByRole("button", { name: "Pairing code" }).click();
  await dialog.getByLabel("Pairing code").fill("RR1-example");
  await dialog.getByLabel(/^Name/).fill("box");
  await dialog.getByRole("button", { name: "Connect and switch" }).click();
  await dialog.waitFor({ state: "hidden" });
  await page.getByRole("button", { name: "Machine: box" }).waitFor();
  assert.deepEqual(setups, [
    { action: "machine", operation: "pair", code: "RR1-example", name: "box" },
  ]);

  await click("Machine: box");
  await click("Forget build");
  assert.deepEqual(setups.at(-1), {
    action: "machine",
    operation: "forget",
    alias: "build",
    identity: "a".repeat(64),
  });
});

test("icon color defaults and independent resource overrides persist and reset", async (t) => {
  const { page, click, go, grid } = await desktop(t);
  const row = page.locator("main [draggable=true]").first();
  const icon = row.locator("[data-resource-icon]");
  const color = async (expected) => {
    await row.locator('[data-icon-color="' + expected + '"]').waitFor();
  };
  const preview = page.locator(
    'main[data-page="settings"] [data-resource-icon="skill"]',
  );
  const settings = async () => {
    await page.keyboard.press("Control+,");
    await click("Interface");
  };
  await settings();
  await click("Change Skills color");
  await page
    .getByRole("group", { name: "Skills color" })
    .getByRole("button", { name: "Blue" })
    .click();
  assert.equal(await preview.getAttribute("data-icon-color"), "#2864bf");
  await page.keyboard.press("Escape");
  await color("#2864bf");
  await click("Discover");
  await page
    .locator(
      'main:visible [data-resource-icon="react"][data-icon-color="#2864bf"]',
    )
    .waitFor();
  assert.equal(
    await page
      .locator('main:visible [data-resource-icon="figma"]')
      .getAttribute("data-icon-color"),
    null,
  );
  await go("Library");
  await page.reload();
  await color("#2864bf");
  await row.click();
  await click("Change resource icon");
  await page.getByLabel("Custom icon color").fill("#ac2266");
  const options = page.locator(
    "dialog button[aria-pressed] [data-resource-icon]",
  );
  assert.equal(
    await options.evaluateAll(
      (els) => new Set(els.map((el) => getComputedStyle(el).color)).size,
    ),
    1,
  );
  assert.equal(
    await page.locator('dialog [data-icon-color="#ac2266"]').count(),
    1,
  );
  await click("Apply color");
  await color("#ac2266");
  assert.equal(await icon.getAttribute("data-resource-icon"), "skill");
  await click("Change resource icon");
  await click("React");
  await page
    .locator('main [draggable=true] [data-resource-icon="react"]')
    .waitFor();
  await page.reload();
  await color("#ac2266");
  await grid();
  await click("Review · This computer · Home · Codex · Off");
  await click("Options");
  await page
    .getByText(/^(All \d+ resources|1 resource)$/)
    .first()
    .click();
  await page
    .locator('details label [data-icon-color="#ac2266"]')
    .first()
    .waitFor();
  await go("Library");
  await row.click();
  await click("Change resource icon");
  await click("Use resource type color");
  await click("Apply color");
  await color("#2864bf");
  assert.equal(await icon.getAttribute("data-resource-icon"), "react");
  await settings();
  await click("Restore defaults");
  assert.equal(await preview.getAttribute("data-icon-color"), null);
  await page.keyboard.press("Escape");
  assert.equal(await icon.getAttribute("data-icon-color"), null);
});
