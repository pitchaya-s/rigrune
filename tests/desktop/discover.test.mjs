import assert from "node:assert/strict";
import test from "node:test";
import { chooseOption, desktop } from "./fixture.mjs";

// Stub public network responses. The CLI still owns the destination and
// validates the version and package for every import.
async function discover(t) {
  const app = await desktop(t);
  await app.page.evaluate(() => {
    const invoke = window.__TAURI_INTERNALS__.invoke;
    window.discoverRequests = [];
    window.__TAURI_INTERNALS__.invoke = (command, params) => {
      const r = params.request;
      if (!["search", "browse", "install"].includes(r.action))
        return invoke(command, params);
      window.discoverRequests.push(r);
      const revision = "a".repeat(40);
      const paths = [
        "skills/one",
        "skills/two",
        ...Array.from({ length: 7 }, (_, i) => "skills/extra-" + i),
      ];
      if (r.action === "search" && r.source && r.query === "frontend") {
        if (r.source === "skillsmp")
          return Promise.resolve({
            source: r.source,
            results: [
              {
                name: "frontend-one",
                repo: "Test/Tools",
                path: "skills/one",
                description: "A matching folder",
              },
              {
                name: "ui-widget",
                repo: "ui/tools",
                path: ".agents/skills/widget",
              },
            ],
          });
        return Promise.resolve({
          source: r.source,
          more: !r.page,
          results: r.page
            ? [{ name: "next-design", repo: "other/widgets", path: "design" }]
            : [
                {
                  name: "ui-widget",
                  repo: "ui/tools",
                  path: ".agents/skills/widget",
                },
                {
                  name: "new-panel",
                  repo: "panels/tools",
                  path: "skills/panel",
                },
              ],
        });
      }
      if (r.action === "search" && r.query !== "frontend")
        return invoke(command, params);
      if (r.action === "search")
        return Promise.resolve({
          results: r.mcp
            ? []
            : [
                { name: "frontend-one", repo: "test/tools" },
                ...Array.from({ length: 8 }, (_, i) => ({
                  name: "frontend-match-" + i,
                  repo: "test/more",
                })),
              ],
        });
      if (r.action === "browse") {
        const path = r.paths?.[0] ?? paths[0];
        return Promise.resolve({
          revision,
          paths,
          path,
          files: ["SKILL.md", "image.png"],
          document: r.file ? null : "Instructions for " + path,
        });
      }
      const selected = r.paths.length ? r.paths : ["skills/" + r.name];
      return invoke(command, {
        ...params,
        request: {
          action: "import",
          group: r.group,
          version: r.version,
          package: {
            format: 1,
            origin: r.repo + "@" + revision,
            paths: selected,
            skills: Object.fromEntries(
              selected.map((path) => [
                path.split("/").pop(),
                { "SKILL.md": "Test" },
              ]),
            ),
            servers: {},
          },
        },
      });
    };
  });
  await app.click("Discover");
  return app;
}

test("Discover installs from a result without opening review or activating a harness", async (t) => {
  const { page, click, left } = await discover(t);
  await click("Install react-testing");
  await page.getByText(/Installed react-testing/).waitFor();
  assert.deepEqual(
    await page.evaluate(() =>
      window.discoverRequests
        .filter((r) => r.action !== "search")
        .map((r) => r.action),
    ),
    ["install"],
  );
  await page.getByRole("heading", { name: /Recommended for you/ }).waitFor();
  const snapshot = left.execute({ action: "scan" });
  assert.equal(snapshot.imports[0].group, "Imported");
  assert.equal(snapshot.assignments.length, 0);
  await click("List");
  await click("Install context7");
  await page.getByText(/Installed context7/).waitFor();
  assert.equal(left.execute({ action: "scan" }).imports.length, 2);
});

test("Discover opens the chosen skill, reviews siblings at the same revision and keeps search state", async (t) => {
  const { page, click, right } = await discover(t);
  await page.getByLabel("Search marketplace").fill("frontend");
  await click("Search online");
  await click("Review frontend-one");
  await page.getByText("Instructions for skills/one").waitFor();
  await page.getByRole("heading", { name: /From the same repo/ }).waitFor();
  await page.getByRole("heading", { name: /Similar skills/ }).waitFor();
  await chooseOption(page, "Skill file", "image.png");
  await page.getByText(/Binary file/).waitFor();
  await click("List");
  await click("Review two");
  await page.getByText("Instructions for skills/two").waitFor();
  await chooseOption(page, "Destination", "lab");
  await page.getByLabel("Collection", { exact: true }).fill("Design");
  await click("Install");
  await page.getByText(/Installed two in Design on lab/).waitFor();
  const requests = await page.evaluate(() => window.discoverRequests);
  for (const request of requests.slice(-2)) {
    assert.deepEqual(request.paths, ["skills/two"]);
    assert.equal(request.revision, "a".repeat(40));
  }
  assert.equal(right.execute({ action: "scan" }).imports[0].group, "Design");
  assert.equal(
    await page.getByLabel("Search marketplace").inputValue(),
    "frontend",
  );
  await page.getByRole("button", { name: "List", pressed: true }).waitFor();
});

test("GitHub cards support selecting a collection in both layouts", async (t) => {
  const { page, click, left } = await discover(t);
  await click("GitHub");
  await page.getByLabel("GitHub repository").fill("test/tools");
  await click("Browse repository");
  await page.getByLabel("Select skills/one").check();
  await click("List");
  await page.getByLabel("Select skills/two").check();
  await click("Review 2 skills");
  await chooseOption(page, "Skill folder", "skills/two");
  await page.getByText("Instructions for skills/two").waitFor();
  await click("Install");
  await page.getByText(/Installed 2 skills/).waitFor();
  assert.deepEqual(left.execute({ action: "scan" }).imports[0].paths, [
    "skills/one",
    "skills/two",
  ]);
});

test("Workspace source switches control online requests and persist until reset", async (t) => {
  const { page, click } = await discover(t);
  const settings = async () => {
    await click("Settings");
    await click("Workspace");
  };
  const source = (name) => page.getByRole("switch", { name, exact: true });
  const requests = () =>
    page.evaluate(() =>
      window.discoverRequests
        .filter((r) => r.action === "search" && r.query === "frontend")
        .map((r) => r.source ?? r.mcp),
    );
  await page.getByLabel("Search marketplace").fill("frontend");
  await settings();
  await source("MCP Registry").click();
  await click("Back");
  await click("Search online");
  await page.getByRole("button", { name: "Review frontend-one" }).waitFor();
  assert.deepEqual(await requests(), [false, "skillsmp", "agentskills"]);

  await settings();
  await source("skills.sh").click();
  await source("SkillsMP").click();
  await source("AgentSkills.in").click();
  await source("MCP Registry").click();
  await click("Back");
  await click("Search online");
  await page.getByText("0 servers from MCP Registry").waitFor();
  assert.deepEqual(await requests(), [false, "skillsmp", "agentskills", true]);

  await settings();
  await source("MCP Registry").click();
  await click("Back");
  assert.ok(
    await page.getByRole("button", { name: "Search online" }).isDisabled(),
  );
  await page.getByText(/Enable a search source/).waitFor();
  assert.equal(await page.getByRole("article").count(), 0);
  assert.ok(await page.getByLabel("Search marketplace").isDisabled());
  assert.deepEqual(await requests(), [false, "skillsmp", "agentskills", true]);

  await page.reload();
  await settings();
  for (const name of [
    "skills.sh",
    "SkillsMP",
    "AgentSkills.in",
    "MCP Registry",
  ])
    assert.equal(await source(name).getAttribute("aria-checked"), "false");
  await click("Reset panel");
  for (const name of [
    "skills.sh",
    "SkillsMP",
    "AgentSkills.in",
    "MCP Registry",
  ])
    assert.equal(await source(name).getAttribute("aria-checked"), "true");
});

test("recommendations refresh only enabled sources and skip installed names", async (t) => {
  const { page, click } = await discover(t);
  await page.getByRole("button", { name: "Review react-testing" }).waitFor();
  await click("Settings");
  await click("Workspace");
  await page.getByRole("switch", { name: "MCP Registry" }).click();
  await click("Back");
  assert.equal(
    await page.getByRole("button", { name: "Review context7" }).count(),
    0,
  );
  await page.evaluate(() => (window.discoverRequests = []));
  await click("Refresh recommendations");
  await page.getByRole("button", { name: "Review react-testing" }).waitFor();
  assert.deepEqual(await page.evaluate(() => window.discoverRequests), [
    { action: "search", query: "skill", mcp: false },
    {
      action: "search",
      query: "skill",
      mcp: false,
      source: "agentskills",
      page: 0,
    },
  ]);
  await click("Install react-testing");
  await page.getByText(/Installed react-testing/).waitFor();
  assert.equal(
    await page.getByRole("button", { name: "Review react-testing" }).count(),
    0,
  );
});

test("skill review limits both sections and expands only this repository", async (t) => {
  const { page, click } = await discover(t);
  await page.getByLabel("Search marketplace").fill("frontend");
  await click("Search online");
  await click("Review frontend-one");
  const cards = page.getByRole("article");
  const siblings = cards.filter({ hasText: "test/tools" });
  const similar = cards.filter({ hasText: "test/more" });
  await page
    .getByRole("heading", { name: /From the same repo.*6 of 8/ })
    .waitFor();
  assert.equal(await siblings.count(), 6);
  assert.equal(await similar.count(), 6);
  await click("See all from this repo");
  assert.equal(await siblings.count(), 8);
  assert.equal(await similar.count(), 6);
  assert.equal(await cards.filter({ hasText: "skills/one" }).count(), 0);
  await click("Show fewer");
  assert.equal(await siblings.count(), 6);
  await click("Settings");
  await click("Workspace");
  const count = page.getByRole("spinbutton", {
    name: "Related skills per section",
  });
  await count.fill("3");
  await click("Back");
  await click("List");
  assert.equal(await siblings.count(), 3);
  assert.equal(await similar.count(), 3);
  await click("See all from this repo");
  assert.equal(await siblings.count(), 8);
  assert.equal(await similar.count(), 3);
  assert.equal(
    await page.evaluate(
      () => window.discoverRequests.filter((r) => r.action === "browse").length,
    ),
    1,
  );
  await page.reload();
  await click("Settings");
  await click("Workspace");
  assert.equal(await count.inputValue(), "3");
  await click("Reset panel");
  assert.equal(await count.inputValue(), "6");
});

test("card menus install into an existing or new collection without review", async (t) => {
  const { page, click, left } = await discover(t);
  await click("Choose collection for react-testing");
  await page
    .getByRole("menuitemcheckbox", { name: "Review", exact: true })
    .click();
  await page
    .getByText("Installed react-testing in Review on This computer.")
    .waitFor();
  await click("List");
  await click("Choose collection for context7");
  await page.getByRole("menuitem", { name: "New collection…" }).click();
  const dialog = page.getByRole("dialog");
  await dialog.getByLabel("Collection name").fill("Research/Docs");
  await dialog.getByRole("button", { name: "Install", exact: true }).click();
  await page
    .getByText("Installed context7 in Research/Docs on This computer.")
    .waitFor();
  const data = left.execute({ action: "scan" });
  assert.deepEqual(data.imports.map((i) => i.group).sort(), [
    "Research/Docs",
    "Review",
  ]);
  assert.equal(data.assignments.length, 0);
  assert.equal(
    await page.evaluate(
      () => window.discoverRequests.filter((r) => r.action === "browse").length,
    ),
    0,
  );
});

test("review can select an existing collection on the destination before installing", async (t) => {
  const { page, click, right } = await discover(t);
  await click("Review react-testing");
  await chooseOption(page, "Destination", "lab");
  await click("Choose collection");
  await page
    .getByRole("menuitemcheckbox", { name: "Review", exact: true })
    .click();
  assert.equal(
    await page.getByLabel("Collection", { exact: true }).inputValue(),
    "Review",
  );
  assert.equal(right.execute({ action: "scan" }).imports.length, 0);
  await click("Install");
  await page.getByText(/Installed react-testing in Review on lab/).waitFor();
  assert.equal(right.execute({ action: "scan" }).imports[0].group, "Review");
});

test("directory search merges duplicates, pages independently and installs by folder", async (t) => {
  const { page, click, left } = await discover(t);
  await page.getByLabel("Search marketplace").fill("frontend");
  await click("Search online");
  const widget = page.getByRole("article").filter({ hasText: "ui-widget" });
  await widget
    .getByTitle("AgentSkills.in, SkillsMP", { exact: true })
    .waitFor();
  assert.equal(await widget.count(), 1);
  await page.getByRole("button", { name: /Load more skills/ }).click();
  await page.getByRole("button", { name: "Review next-design" }).waitFor();
  assert.equal(await widget.count(), 1);
  await click("Review ui-widget");
  await page.getByText("Instructions for .agents/skills/widget").waitFor();
  await click("Back to results");
  await click("Install new-panel");
  await page.getByText(/Installed new-panel/).waitFor();
  assert.deepEqual(left.execute({ action: "scan" }).imports[0].paths, [
    "skills/panel",
  ]);
});

test("an individual directory can search alone and a failed source leaves other results available", async (t) => {
  const { page, click } = await discover(t);
  const toggle = async (name) =>
    page.getByRole("switch", { name, exact: true }).click();
  await click("Settings");
  await click("Workspace");
  await toggle("skills.sh");
  await toggle("MCP Registry");
  await toggle("SkillsMP");
  await click("Back");
  await page.getByLabel("Search marketplace").fill("frontend");
  await click("Search online");
  await page.getByRole("button", { name: "Review new-panel" }).waitFor();
  assert.deepEqual(
    await page.evaluate(() =>
      window.discoverRequests
        .filter((r) => r.query === "frontend")
        .map((r) => r.source),
    ),
    ["agentskills"],
  );
  await click("Settings");
  await click("Workspace");
  await toggle("SkillsMP");
  await click("Back");
  await page.evaluate(() => {
    const invoke = window.__TAURI_INTERNALS__.invoke;
    window.__TAURI_INTERNALS__.invoke = (command, params) =>
      params.request.source === "skillsmp" &&
      params.request.query === "frontend"
        ? Promise.reject(new Error("Rate limited"))
        : invoke(command, params);
  });
  await click("Search online");
  await page.getByText("Couldn’t search SkillsMP: Rate limited").waitFor();
  await page.getByRole("button", { name: "Review new-panel" }).waitFor();
});
