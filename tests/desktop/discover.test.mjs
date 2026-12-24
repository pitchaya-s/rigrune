import assert from "node:assert/strict";
import test from "node:test";
import { chooseOption, desktop } from "./fixture.mjs";

const sources = [
  "skills.sh",
  "SkillsMP",
  "AgentSkills.in",
  "Awesome Copilot",
  "Claude Code plugins",
  "aitmpl.com",
  "claudeskills.info",
  "MCP Registry",
  "GitHub MCP Registry",
  "Docker MCP Catalog",
];

// Stub public network responses. The CLI still owns the destination and
// validates the version and package for every import.
async function discover(t) {
  const app = await desktop(t);
  await app.page.evaluate(() => {
    const invoke = window.__TAURI_INTERNALS__.invoke;
    window.discoverRequests = [];
    window.__TAURI_INTERNALS__.invoke = (command, params) => {
      const r = params.request;
      if (
        !["search", "browse", "install"].includes(r.action) &&
        !(r.action === "abilities" && r.repo)
      )
        return invoke(command, params);
      window.discoverRequests.push(r);
      const revision = "a".repeat(40);
      const paths = [
        "skills/one",
        "skills/two",
        ...Array.from({ length: 7 }, (_, i) => "skills/extra-" + i),
      ];
      if (r.action === "search" && r.source && r.query === "frontend") {
        if (r.source === "aitmpl" || r.source === "claudeskills")
          return Promise.resolve({
            source: r.source,
            results: [
              r.source === "aitmpl"
                ? {
                    name: "ui-reviewer",
                    repo: "agents/collection",
                    path: "agents/ui-reviewer.md",
                    kind: "Agent",
                    installs: 50,
                    description: "Reviews UI changes",
                  }
                : {
                    name: "ship-ui",
                    title: "Ship UI",
                    repo: "agents/collection",
                    path: "commands/ship-ui.md",
                    kind: "Command",
                  },
            ],
          });
        if (r.source === "plugins")
          return Promise.resolve({
            source: r.source,
            results: [
              {
                name: "ui-kit",
                kind: "Plugin",
                repo: "test/kits",
                path: "kit",
              },
            ],
          });
        if (["copilot", "github", "docker"].includes(r.source))
          return Promise.resolve({ source: r.source, results: [] });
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
      // Agents and commands are single Markdown files.
      const kindOf = (path) =>
        path.startsWith("agents/")
          ? "Agent"
          : path.startsWith("commands/")
            ? "Command"
            : undefined;
      if (r.action === "abilities")
        return Promise.resolve({
          revision,
          can: r.paths.some((path) => kindOf(path) === "Command")
            ? [
                {
                  what: "Runs commands as soon as you use it",
                  notable: true,
                  brief: false,
                  more: 0,
                  found: [
                    {
                      path: "commands/ship-ui.md",
                      file: "ship-ui.md",
                      line: 1,
                      text: "git status",
                      notable: true,
                    },
                  ],
                },
              ]
            : [],
        });
      if (r.action === "browse" && kindOf(r.paths?.[0] ?? "")) {
        const path = r.paths[0];
        const file = path.split("/").pop();
        return Promise.resolve({
          revision,
          paths: ["agents/ui-reviewer.md", "commands/ship-ui.md"],
          kinds: {
            "agents/ui-reviewer.md": "Agent",
            "commands/ship-ui.md": "Command",
          },
          path,
          kind: kindOf(path),
          files: [file],
          document: "Instructions for " + path,
        });
      }
      if (r.plugin)
        return Promise.resolve({
          revision,
          paths: ["kit/skills/one", "kit/skills/two"],
          servers: [{ name: "kit-docs", url: "https://docs.example/mcp" }],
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
      const files = (kind) =>
        Object.fromEntries(
          selected
            .filter((path) => kindOf(path) === kind)
            .map((path) => [
              path.split("/").pop(),
              "---\ndescription: Test\n---\nTest",
            ]),
        );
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
              selected
                .filter((path) => !kindOf(path))
                .map((path) => [path.split("/").pop(), { "SKILL.md": "Test" }]),
            ),
            agents: files("Agent"),
            commands: files("Command"),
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
  assert.equal(snapshot.imports[0].group, "");
  assert.ok(!snapshot.catalog.groups.includes("Imported"));
  assert.equal(snapshot.assignments.length, 0);
  await click("List");
  await click("Install context7");
  await page.getByText(/Installed context7/).waitFor();
  const after = left.execute({ action: "scan" });
  assert.equal(after.imports.length, 2);
  assert.deepEqual(after.catalog.groups, snapshot.catalog.groups);
  assert.ok(after.imports.every((entry) => entry.group === ""));
});

test("Discover opens the chosen skill, reviews siblings at the same revision and keeps search state", async (t) => {
  const { page, click, right } = await discover(t);
  await page.getByLabel("Search marketplace").fill("frontend");
  await page.getByLabel("Search marketplace").press("Enter");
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
  await page.getByLabel("Search marketplace").press("Enter");
  await page.getByRole("button", { name: "Review frontend-one" }).waitFor();
  const first = [
    false,
    "skillsmp",
    "agentskills",
    "copilot",
    "plugins",
    "aitmpl",
    "claudeskills",
    "github",
    "docker",
  ];
  assert.deepEqual(await requests(), first);

  await settings();
  for (const name of sources) await source(name).click();
  await click("Back");
  await page.getByLabel("Search marketplace").press("Enter");
  await page.getByText("From MCP Registry").waitFor();
  assert.deepEqual(await requests(), [...first, true]);

  await settings();
  await source("MCP Registry").click();
  await click("Back");
  assert.equal(
    await page.getByRole("button", { name: "Search online" }).count(),
    0,
  );
  await page.getByText(/Enable a search source/).waitFor();
  assert.equal(await page.getByRole("article").count(), 0);
  assert.ok(await page.getByLabel("Search marketplace").isDisabled());
  assert.deepEqual(await requests(), [...first, true]);

  await page.reload();
  await settings();
  for (const name of sources)
    assert.equal(await source(name).getAttribute("aria-checked"), "false");
  await click("Restore defaults");
  for (const name of sources)
    assert.equal(await source(name).getAttribute("aria-checked"), "true");
});

test("recommendations refresh only enabled sources and skip installed names", async (t) => {
  const { page, click } = await discover(t);
  await page.getByRole("button", { name: "Review react-testing" }).waitFor();
  await click("Settings");
  await click("Workspace");
  await page.getByRole("switch", { name: "MCP Registry", exact: true }).click();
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
    ...[
      ["agentskills", "skill"],
      ["copilot", "skill"],
      ["plugins", "review"],
      ["aitmpl", "review"],
      ["claudeskills", "review"],
      ["github", "tools"],
      ["docker", "tools"],
    ].map(([source, query]) => ({
      action: "search",
      query,
      mcp: false,
      source,
      page: 0,
    })),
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
  await page.getByLabel("Search marketplace").press("Enter");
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
  await click("Restore defaults");
  assert.equal(await count.inputValue(), "6");
});

test("card menus install into an existing or new collection without review", async (t) => {
  const { page, click, left } = await discover(t);
  await click("Choose collection for react-testing");
  await page
    .getByRole("menuitemcheckbox", { name: "Review", exact: true })
    .click();
  await page
    .getByText("Installed react-testing in Review on this computer.")
    .waitFor();
  await click("List");
  await click("Choose collection for context7");
  await page.getByRole("menuitem", { name: "New collection…" }).click();
  const dialog = page.getByRole("dialog");
  await dialog.getByLabel("Collection name").fill("Research/Docs");
  await dialog.getByRole("button", { name: "Install", exact: true }).click();
  await page
    .getByText("Installed context7 in Research/Docs on this computer.")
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
  await page.getByLabel("Search marketplace").press("Enter");
  const widget = page.getByRole("article").filter({ hasText: "ui-widget" });
  await widget
    .getByTitle("AgentSkills.in, SkillsMP", { exact: true })
    .waitFor();
  assert.equal(await widget.count(), 1);
  await page.getByRole("button", { name: /Load more results/ }).click();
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
  for (const name of sources.filter((name) => name !== "AgentSkills.in"))
    await toggle(name);
  await click("Back");
  await page.getByLabel("Search marketplace").fill("frontend");
  await page.getByLabel("Search marketplace").press("Enter");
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
  await page.getByLabel("Search marketplace").press("Enter");
  await page.getByText("Couldn’t search SkillsMP: Rate limited").waitFor();
  await page.getByRole("button", { name: "Review new-panel" }).waitFor();
});

test("a plugin opens on what it has and installs what is selected", async (t) => {
  const { page, click, left } = await discover(t);
  await page.getByLabel("Search marketplace").fill("frontend");
  await page.getByLabel("Search marketplace").press("Enter");
  await click("Open ui-kit");
  await page.getByRole("button", { name: "Install kit-docs" }).waitFor();
  await page.getByLabel("Select kit/skills/two").uncheck();
  await click("Review 1 skill");
  await page.getByText("Instructions for kit/skills/one").waitFor();
  await click("Install");
  await page.getByText(/Installed one/).waitFor();
  assert.deepEqual(left.execute({ action: "scan" }).imports[0].paths, [
    "kit/skills/one",
  ]);
  await click("Back to results");
  await page.getByRole("button", { name: "Open ui-kit" }).waitFor();
});

test("agents and commands are found, reviewed and installed as single files", async (t) => {
  const { page, click, left } = await discover(t);
  await page.getByLabel("Search marketplace").fill("frontend");
  await page.getByLabel("Search marketplace").press("Enter");
  await page.getByRole("button", { name: "Review ui-reviewer" }).waitFor();
  const types = page.getByRole("group", { name: "Filter by type" });
  const pressed = async () =>
    (await types.getByRole("button", { pressed: true }).allInnerTexts()).map(
      (text) => text.trim(),
    );
  await click("Agents");
  const cards = page.getByRole("article");
  assert.equal(await cards.count(), 1);
  await cards.getByText("Agent", { exact: true }).waitFor();
  // Types combine: agents and commands together, then commands alone.
  await click("Commands");
  assert.equal(await cards.count(), 2);
  assert.deepEqual(await pressed(), ["Agents", "Commands"]);
  await click("Agents");
  await page.getByRole("button", { name: "Review Ship UI" }).waitFor();
  assert.equal(await cards.count(), 1);
  assert.deepEqual(await pressed(), ["Commands"]);

  await click("Review Ship UI");
  await page.getByText("Instructions for commands/ship-ui.md").waitFor();
  await page.getByText("Runs commands as soon as you use it").waitFor();
  // A finding leads to its line.
  await click("ship-ui.md:1");
  await page
    .locator("mark", { hasText: "Instructions for commands/ship-ui.md" })
    .waitFor();
  await page.getByRole("heading", { name: /From the same repo/ }).waitFor();
  await page.getByRole("button", { name: "Review ui-reviewer" }).waitFor();
  await click("Back to results");

  await click("Commands");
  assert.deepEqual(await pressed(), ["All types"]);
  await click("Agents");
  await click("Review ui-reviewer");
  await page.getByText("Instructions for agents/ui-reviewer.md").waitFor();
  await page.getByText(/This saves the agent to your library/).waitFor();
  assert.equal(
    await page.getByText("Runs commands as soon as you use it").count(),
    0,
  );
  await click("Install");
  await page.getByText(/Installed ui-reviewer/).waitFor();
  const scan = left.execute({ action: "scan" });
  const agent = scan.inventory.items.find((i) => i.kind === "Agent");
  assert.equal(agent.name, "ui-reviewer.md");
  assert.deepEqual(scan.imports[0].paths, ["agents/ui-reviewer.md"]);
  // Install returns to the agent results, now matched to the library.
  await cards.getByText("Name in library").waitFor();
});

test("Discover waits for a typing pause, ignores late results and submits Enter once", async (t) => {
  const { page } = await discover(t);
  await page.evaluate(() => {
    const invoke = window.__TAURI_INTERNALS__.invoke;
    window.queries = [];
    let release;
    const slow = new Promise((resolve) => {
      release = resolve;
    });
    window.finishSearch = () => release({ results: [] });
    window.__TAURI_INTERNALS__.invoke = (command, params) => {
      const { action, query } = params.request;
      if (action === "search" && ["fro", "slow", "frontend"].includes(query)) {
        window.queries.push(query);
        if (query === "slow") return slow;
        if (query === "fro") return Promise.resolve({ results: [] });
      }
      return invoke(command, params);
    };
  });
  const input = page.getByLabel("Search marketplace");
  const queries = () => page.evaluate(() => window.queries);
  await input.fill("fro");
  await input.fill("slow");
  assert.deepEqual(await queries(), []);
  await page.waitForFunction(() => window.queries.includes("slow"));
  assert.ok(await input.isEditable());
  await input.fill("frontend");
  await input.press("Enter");
  const result = page.getByRole("button", { name: "Review frontend-one" });
  await result.waitFor();
  const sent = await queries();
  assert.ok(!sent.includes("fro"));
  await page.evaluate(() => window.finishSearch());
  await page.waitForTimeout(650);
  assert.deepEqual(await queries(), sent);
  assert.ok(await result.isVisible());
  await input.fill("fro");
  await input.clear();
  await page.waitForTimeout(650);
  assert.deepEqual(await queries(), sent);
});
