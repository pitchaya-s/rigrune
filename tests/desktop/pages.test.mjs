import test from "node:test";
import assert from "node:assert/strict";
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { desktop } from "./fixture.mjs";

test("marketplace and deployment keep their work across main pages", async (t) => {
  const { page, click } = await desktop(t);
  const sidebar = page.locator("aside");
  await sidebar
    .getByRole("heading", { name: "Library", exact: true })
    .waitFor();
  assert.equal(
    await sidebar
      .getByRole("button", { name: "Library", exact: true, expanded: true })
      .count(),
    1,
  );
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
  const chosen = page.getByRole("group", { name: "Deploy to" });
  const choose = (name) =>
    chosen.getByRole("button", { name, exact: true }).click();
  await choose("Kiro");
  await choose("Codex");
  await click("Add Review");
  // What isn't deployed yet follows the harnesses.
  await choose("Claude Code");
  await page.getByRole("button", { name: "Review 2 destinations" }).waitFor();
  await choose("Claude Code");
  await click("Review 1 destination");
  await page.getByRole("heading", { name: "Review changes" }).waitFor();
  await click("Discover");
  assert.match(await json.inputValue(), /context7/);
  await click("Back");
  assert.equal(await market.inputValue(), "context7");
  await click("Deploy & sync");
  await click("Back to selection");
  await click("Review · This computer · Home · Codex · Deploy");
  await page.locator("aside").getByTitle("Review", { exact: true }).click();
  await click("Deploy Review");
  await page.getByRole("button", { name: "Review deployment" }).waitFor();
  assert.equal(await page.locator("dialog").count(), 0);
  await click("Review deployment");
  await click("Deploy to Claude Code");
  await page.getByText("Deployed Review to Claude Code.").waitFor();
  await page
    .getByRole("button", {
      name: "Review · This computer · Home · Claude Code · On",
    })
    .waitFor();
  await click("More for Review");
  await page.getByRole("menuitem", { name: "Claude Code" }).click();
  await click("Review removal");
  await click("Remove from Claude Code");
  await page.getByText("Nothing is deployed here.").waitFor();
});

test("library scope and reader filters combine several choices without native popups", async (t) => {
  const { page } = await desktop(t);
  const rows = page.locator("main [draggable=true]");
  const scope = page.getByRole("combobox", { name: "Filter by scope" });
  const option = (name) => page.getByRole("option", { name, exact: true });
  await scope.click();
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  // The menu stays open so several scopes can be ticked in a row.
  assert.equal(await scope.innerText(), "Home");
  const home = await rows.count();
  await option("Sources").click();
  assert.equal(await scope.innerText(), "2 scopes");
  assert.equal(await rows.count(), home);
  await option("Home").click();
  assert.equal(await scope.innerText(), "Sources");
  assert.equal(await rows.count(), 0);
  await page.keyboard.press("Escape");
  assert.equal(await scope.innerText(), "Sources");
  await scope.click();
  await option("All scopes").click();
  await page.keyboard.press("Escape");
  assert.equal(await scope.innerText(), "All scopes");
  const reader = page.getByRole("combobox", { name: "Filter by reader" });
  await reader.click();
  await option("Kiro").click();
  assert.equal(await rows.count(), 1);
  assert.equal(await reader.innerText(), "Kiro");
  await option("All readers").click();
  await page.keyboard.press("Escape");
  assert.equal(await reader.innerText(), "All readers");
});

test("the type filter combines types and moves the ones that don't fit into More", async (t) => {
  const { page, left, click } = await desktop(t);
  const claude = join(left.home, ".claude");
  for (const dir of ["agents", "commands"])
    mkdirSync(join(claude, dir), { recursive: true });
  writeFileSync(
    join(claude, "agents/reviewer.md"),
    "---\nname: reviewer\ndescription: Reviews changes\n---\nReview the diff.\n",
  );
  writeFileSync(join(claude, "commands/fix.md"), "Fix the failing test.\n");
  writeFileSync(join(claude, "CLAUDE.md"), "Prefer small commits.\n");
  await page.reload();
  await page.getByRole("button", { name: /^All resources/ }).click();
  const rows = page.locator("main [draggable=true]");
  await rows.filter({ hasText: "reviewer" }).waitFor();
  const total = await rows.count();
  const types = page.getByRole("group", { name: "Filter by type" });
  const pressed = async () =>
    (await types.getByRole("button", { pressed: true }).allInnerTexts()).map(
      (text) => text.trim(),
    );
  const more = page.getByRole("combobox", { name: "More types" });
  assert.equal(await more.count(), 0);

  await click("Agents");
  assert.equal(await rows.count(), 1);
  await click("Commands");
  assert.equal(await rows.count(), 2);
  assert.deepEqual(await pressed(), ["Agents", "Commands"]);
  await click("All types");
  assert.deepEqual(await pressed(), ["All types"]);
  assert.equal(await rows.count(), total);
  // Choosing every type is the same as choosing none.
  for (const name of ["Skills", "Agents", "Commands", "Instructions"])
    await click(name);
  assert.deepEqual(await pressed(), ["All types"]);

  await page.setViewportSize({ width: 700, height: 720 });
  await more.waitFor();
  const visible = await types.getByRole("button").allInnerTexts();
  assert(visible.length < 5, visible.join(", "));
  assert.equal(
    await page.evaluate(
      () => document.documentElement.scrollWidth - innerWidth,
    ),
    0,
  );
  await more.click();
  const hidden = page.getByRole("listbox", { name: "More types" });
  const option = hidden.getByRole("option").last();
  const name = (await option.innerText()).trim();
  await option.click();
  // The menu stays open so several hidden types can be chosen in turn.
  assert.equal(await option.getAttribute("aria-selected"), "true");
  await page.keyboard.press("Escape");
  assert.equal(await hidden.count(), 0);
  assert.match(await more.innerText(), /More\s*1/);
  assert.equal(await rows.count(), 1);

  await page.setViewportSize({ width: 1280, height: 720 });
  await page.getByRole("combobox", { name: "More types" }).waitFor({
    state: "detached",
  });
  assert.deepEqual(await pressed(), [name]);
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
  await page
    .getByRole("group", { name: "Theme" })
    .getByRole("button", { name: "System", exact: true })
    .click();
  await theme("light");
  await page.emulateMedia({ colorScheme: "dark" });
  await theme("dark");
});

test("library dividers resize rows, persist across reloads and reset", async (t) => {
  const { page, click } = await desktop(t);
  const resource = page.getByRole("separator", { name: "Resize Resource" });
  const readers = page.getByRole("separator", { name: "Resize Readers" });
  const sizes = () =>
    page
      .locator("main [draggable=true]")
      .first()
      .evaluate((row) =>
        // Name, readers and collections. The type column between them is fixed.
        [1, 3, 4].map((i) => row.children[i].getBoundingClientRect().width),
      );
  const initial = await sizes();
  assert.ok(initial[0] <= 280);
  assert.equal(initial[1], 100);
  const box = await resource.boundingBox();
  const x = box.x + box.width / 2,
    y = box.y + box.height / 2;
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x - 40, y, { steps: 5 });
  await page.mouse.up();
  assert.deepEqual(await sizes(), [
    initial[0] - 40,
    initial[1] + 40,
    initial[2],
  ]);
  await readers.press("ArrowLeft");
  const custom = [initial[0] - 40, initial[1] + 30, initial[2] + 10];
  assert.deepEqual(await sizes(), custom);
  await page.reload();
  await resource.waitFor();
  assert.deepEqual(await sizes(), custom);
  await page.setViewportSize({ width: 980, height: 640 });
  await page.waitForFunction(() => {
    const el = document.querySelector("main [draggable=true]");
    return el.scrollWidth <= el.clientWidth;
  });
  await page.setViewportSize({ width: 1280, height: 720 });
  await click("Reset column widths");
  assert.deepEqual(await sizes(), initial);
});

test("reader icons and collection labels fill the space as the divider moves", async (t) => {
  const { page, left } = await desktop(t);
  const skill = join(left.home, ".agents/skills/shared");
  mkdirSync(skill, { recursive: true });
  writeFileSync(join(skill, "SKILL.md"), "Example");
  const { catalog, version } = left.execute({ action: "scan" });
  const groups = ["Design", "Documentation", "Testing"];
  catalog.groups.push(...groups);
  catalog.labels[skill] = { groups, tags: [], favorite: false };
  left.execute({ action: "save", version, catalog });
  await page.reload();
  await page.setViewportSize({ width: 1500, height: 800 });
  const row = page
    .locator("main [draggable=true]")
    .filter({ hasText: "shared" });
  const icons = row.locator(":scope > div").first();
  const chips = row.locator(":scope > div").last();
  await row.waitFor();
  await page.evaluate(() => document.fonts.ready);
  assert.equal(await chips.getByRole("button").count(), 3);
  const divider = page.getByRole("separator", { name: "Resize Readers" });
  const box = await divider.boundingBox();
  const x = box.x + box.width / 2,
    y = box.y + box.height / 2;
  // All seven readers fit by default. Narrow the column until they overflow.
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x - 60, y, { steps: 5 });
  await icons.locator("small").waitFor();
  await page.mouse.move(x + 120, y, { steps: 5 });
  await icons.locator("small").waitFor({ state: "hidden" });
  await chips.locator("small").waitFor();
  assert.ok((await chips.getByRole("button").count()) < 3);
  await page.mouse.move(x - 60, y, { steps: 5 });
  await page.mouse.up();
  await icons.locator("small").waitFor();
  await chips.locator("small").waitFor({ state: "hidden" });
  // A label opens its collection with the same resource chosen.
  await chips.getByRole("button", { name: "Testing" }).click();
  await page.getByRole("heading", { level: 1, name: "Testing" }).waitFor();
  await page.getByRole("heading", { level: 2, name: "shared" }).waitFor();
});

test("resource details and file editor span the workspace beside the toolbar", async (t) => {
  const { page, click } = await desktop(t);
  const bar = page.locator('header[data-page="library"]');
  await page.setViewportSize({ width: 980, height: 700 });
  await page.locator("aside").getByTitle("Review", { exact: true }).click();
  for (const name of ["details", "file editor"]) {
    if (name === "file editor") await click("Edit file");
    const divider = page.getByRole("separator", {
      name: "Resize " + name,
      exact: true,
    });
    const pane = await divider.evaluate((el) =>
      el.parentElement.getBoundingClientRect().toJSON(),
    );
    assert.equal(pane.y, 0);
    assert.equal(pane.bottom, 700);
    assert.ok(
      await bar.evaluate((el, x) => {
        const bounds = el.getBoundingClientRect();
        return (
          bounds.right === x &&
          [...el.querySelectorAll("button,input")].every((control) => {
            const box = control.getBoundingClientRect();
            return (
              box.top >= bounds.top &&
              box.bottom <= bounds.bottom &&
              box.right <= bounds.right
            );
          })
        );
      }, pane.x),
    );
  }
});

test("workspace panels resize, collapse and remember their widths", async (t) => {
  const { page, click } = await desktop(t);
  const divider = (name) =>
    page.getByRole("separator", { name: "Resize " + name, exact: true });
  const width = (name) =>
    divider(name).evaluate((el) => el.parentElement.offsetWidth);
  const before = await width("navigation");
  const box = await divider("navigation").boundingBox();
  await page.mouse.move(box.x + 4, box.y + 70);
  await page.mouse.down();
  await page.mouse.move(box.x + 44, box.y + 70, { steps: 4 });
  await page.mouse.up();
  assert.equal(await width("navigation"), before + 40);
  const details = await width("details");
  await divider("details").press("ArrowLeft");
  assert.equal(await width("details"), details + 16);
  await page.locator("section").getByTitle("Hide details").click();
  await divider("details").waitFor({ state: "hidden" });
  await page.locator("header").getByTitle("Show details").click();
  await click("Discover");
  await page.locator("aside").getByTitle("Hide navigation").click();
  await page
    .getByRole("navigation", { name: "Main navigation" })
    .waitFor({ state: "hidden" });
  await click("Show navigation");
  assert.equal(await width("navigation"), before + 40);
  await page.reload();
  assert.equal(await width("details"), details + 16);
  await divider("navigation").dblclick();
  assert.equal(await width("navigation"), before);
  await divider("details").press("Home");
  assert.equal(await width("details"), details);
});

test("a collection row stages visible harnesses and keeps deployed ones", async (t) => {
  const { page, click, left, grid } = await desktop(t);
  const request = {
    action: "switch",
    target: { group: "Review", harness: "Grok", project: null },
    enable: true,
  };
  left.execute({ ...request, review: left.execute(request).review });
  await click("Rescan");
  await grid();
  const row = page.locator('tr[data-group="Review"]');
  const heading = row.locator("th button");
  const active = row.locator('td[data-harness="Grok"] button');
  // Kiro already reads this skill from its own folder. Taking that over needs
  // a click on its cell, so the row leaves it alone.
  const there = row.locator('td button[aria-label$="Already there"]');
  assert.deepEqual(
    await there.evaluateAll((cells) =>
      cells.map((cell) => cell.closest("td").dataset.harness),
    ),
    ["Kiro"],
  );
  const available = (await row.locator("td button").count()) - 2;
  assert.ok(available > 1);
  await heading.click();
  assert.equal(
    await row.locator("td button[aria-pressed=true]").count(),
    available,
  );
  assert.equal(await active.getAttribute("aria-pressed"), "false");
  await heading.press("Enter");
  assert.equal(await row.locator("td button[aria-pressed=true]").count(), 0);
  await heading.click();
  await click("Review " + available + " destinations");
  const changes = page.getByRole("list", { name: "Planned changes" });
  await changes.waitFor();
  assert.equal(await changes.locator("li strong").count(), available);
  assert.ok(!(await changes.innerText()).includes("Grok stops reading"));
  assert.ok(await changes.evaluate((el) => el.scrollWidth <= el.clientWidth));
  assert.equal(left.execute({ action: "scan" }).assignments.length, 1);
});

test("Grok stays selectable when Claude Code is staged with isolation on", async (t) => {
  const { page, click, grid } = await desktop(t);
  await grid();
  const cell = (harness) =>
    page.getByRole("button", {
      name: `Review · This computer · Home · ${harness} · Off`,
      exact: true,
    });
  await cell("Claude Code").click();
  await cell("Grok").click();
  assert.equal(
    await page.locator("main table button[aria-pressed=true]").count(),
    2,
  );
});

test("a harness reading Claude Code's skill folder shows the collection as provided", async (t) => {
  const { page, click, left, grid } = await desktop(t);
  const target = { group: "Review", harness: "Claude Code", project: null };
  const preview = left.execute({ action: "switch", target, enable: true });
  left.execute({
    action: "switch",
    target,
    enable: true,
    review: preview.review,
  });
  await click("Rescan");
  await grid();
  // Deployment isolation starts on, so OpenCode doesn't load Claude Code's skill and
  // its cell stays available. Codex reads only its own folder.
  const cell = (harness, state) =>
    page
      .getByRole("button", {
        name: `Review · This computer · Home · ${harness} · ${state}`,
      })
      .waitFor();
  await cell("OpenCode", "Off");
  await cell("Grok", "Off");
  await cell("Codex", "Off");

  // With the switch off, OpenCode reads ~/.claude/skills, so Claude Code
  // already gives it the skill.
  await click("Settings");
  await click("Deployment");
  const panel = page.getByRole("main", { name: "Deployment" });
  const name = "OpenCode · Deployment isolation";
  await panel.getByRole("switch", { name }).click();
  await panel.getByRole("switch", { name, checked: false }).waitFor();
  const grok = "Grok · Deployment isolation";
  await panel.getByRole("switch", { name: grok }).click();
  await panel.getByRole("switch", { name: grok, checked: false }).waitFor();
  await click("Back");
  await page
    .getByRole("img", {
      name: "Review · This computer · Home · Grok · Provided by Claude Code",
    })
    .waitFor();
  const provided = page.getByRole("img", {
    name: "Review · This computer · Home · OpenCode · Provided by Claude Code",
  });
  await provided.waitFor();
  assert.equal(
    await provided.getAttribute("title"),
    "Provided by Claude Code. Change it there.",
  );
});

test("Readers follow deployed skill rules and respond to a switch change", async (t) => {
  const { page, left, click } = await desktop(t);
  const skill = join(left.home, ".claude/skills/reviewer");
  for (const path of [
    skill,
    ...[".grok", ".config/kilo", ".config/opencode"].map((dir) =>
      join(left.home, dir),
    ),
  ])
    mkdirSync(path, { recursive: true });
  writeFileSync(
    join(skill, "SKILL.md"),
    "---\nname: review-code\ndescription: Review a change\n---\nReview",
  );
  const { catalog, version } = left.execute({ action: "scan" });
  catalog.groups.push("Reviewer");
  catalog.labels[skill] = { groups: ["Reviewer"], tags: [], favorite: false };
  left.execute({ action: "save", catalog, version });
  await click("Rescan");
  const row = page
    .getByRole("checkbox", { name: "Select reviewer", exact: true })
    .locator("..");
  await row.getByTitle(/Grok/).waitFor();
  const request = {
    action: "switch",
    target: { group: "Reviewer", harness: "Claude Code", project: null },
    enable: true,
    adopt: true,
  };
  const plan = left.execute(request);
  assert.deepEqual(plan.blocked, []);
  left.execute({ ...request, review: plan.review });
  await click("Rescan");
  await row.getByTitle("Claude Code, Cursor", { exact: true }).waitFor();
  await page.keyboard.press("Control+,");
  await click("Deployment");
  const control = page.getByRole("switch", {
    name: "OpenCode · Deployment isolation",
  });
  await control.click();
  await page
    .getByRole("switch", {
      name: "OpenCode · Deployment isolation",
      checked: false,
    })
    .waitFor();
  await click("Back");
  const title = await row.getByTitle(/OpenCode/).getAttribute("title");
  assert.deepEqual(title.split(", ").sort(), [
    "Claude Code",
    "Cursor",
    "OpenCode",
  ]);
});

test("resource actions distinguish config entries from whole files", async (t) => {
  const { page, left } = await desktop(t);
  const folder = join(left.home, ".claude");
  mkdirSync(folder, { recursive: true });
  writeFileSync(
    join(folder, "settings.json"),
    JSON.stringify({
      hooks: {
        PreToolUse: [
          {
            matcher: "Bash",
            hooks: [
              { type: "command", command: "~/.claude/hooks/guard-shell.sh" },
            ],
          },
        ],
      },
    }),
  );
  writeFileSync(
    join(left.home, ".claude.json"),
    JSON.stringify({ mcpServers: { lookup: { command: "docs" } } }),
  );
  await page.reload();
  for (const [name, label] of [
    ["alpha", "Edit file"],
    ["lookup", "Edit config"],
    ["guard-shell", "Edit config"],
  ]) {
    const row = page.locator("main [draggable=true]").filter({
      has: page.getByRole("checkbox", {
        name: "Select " + name,
        exact: true,
      }),
    });
    await row.click();
    await page.getByRole("button", { name: label, exact: true }).waitFor();
    await row.click({ button: "right" });
    await page.getByRole("menuitem", { name: label, exact: true }).waitFor();
    await page.keyboard.press("Escape");
  }
});
