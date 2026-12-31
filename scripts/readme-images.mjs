// Pictures for the README, with a made-up setup on two machines. Run after
// npm run build and cargo build.
import { desktop } from "../tests/desktop/fixture.mjs";
import { about, instructions, sessions } from "./readme-sample.mjs";
import { configure, forbid } from "./rules.mjs";
import { notes, settle } from "./notes.mjs";
import { repository } from "./repository.mjs";
import { trials } from "./answers.mjs";
import { sessions as talks } from "./sessions.mjs";
import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";

const only = process.argv.slice(2);
const cleanup = [];
const { left, right, page, click, go } = await desktop(
  { after: (f) => cleanup.push(f) },
  { machine: "build-server" },
);

/** Put a setup in a home folder: files, then collections with what's in them. */
function furnish(
  { home, execute },
  { files, projects, groups, favorites = [] },
) {
  rmSync(home + "/.kiro", { recursive: true });
  rmSync(home + "/project", { recursive: true });
  for (const [path, body] of Object.entries(files)) {
    mkdirSync(dirname(home + "/" + path), { recursive: true });
    writeFileSync(
      home + "/" + path,
      typeof body === "string" ? body : JSON.stringify(body, null, 2) + "\n",
    );
  }
  const { catalog, version, inventory } = execute({ action: "scan" });
  catalog.projects = projects.map((name) => home + "/" + name);
  catalog.groups = Object.keys(groups);
  catalog.labels = {};
  for (const item of inventory.items) {
    const name = item.name.replace(/\.md$/, "");
    const inside = catalog.groups.filter((g) => groups[g].includes(name));
    if (inside.length)
      catalog.labels[item.id] = {
        groups: inside,
        tags: [],
        favorite: favorites.includes(name),
      };
  }
  execute({ action: "save", catalog, version });
}
const doc = (name, body = "", description = about[name]) =>
  `---\nname: ${name}\ndescription: ${description}\n---\n\n${body}\n`;
const skills = (folder, list) =>
  Object.fromEntries(
    Object.entries(list).map(([name, body]) => [
      `${folder}/${name}/SKILL.md`,
      doc(name, body),
    ]),
  );

const servers = {
  context7: { command: "npx", args: ["-y", "@upstash/context7-mcp"] },
  github: { type: "http", url: "https://api.githubcopilot.com/mcp/" },
  grafana: { type: "http", url: "https://grafana.example.com/mcp" },
  postgres: {
    command: "npx",
    args: ["-y", "@modelcontextprotocol/server-postgres"],
  },
};
const everywhere = {
  ...skills(".claude/skills", {
    "api-errors": "",
    "browser-testing": "",
    "db-migrations": "",
    "incident-notes": "",
  }),
  ...skills(".agents/skills", { "commit-messages": "" }),
  ".claude/agents/log-reader.md": doc(
    "log-reader",
    "Read the log from the top and stop at the first error.",
  ),
};

furnish(left, {
  projects: ["code/storefront", "code/payments-api"],
  favorites: ["pr-review", "db-migrations"],
  groups: {
    Backend: ["db-migrations", "postgres"],
    Frontend: ["accessibility-audit", "browser-testing", "figma", "context7"],
    "On call": ["incident-notes", "log-reader", "grafana"],
    Release: ["changelog", "release-notes", "ship"],
    Review: ["pr-review", "commit-messages", "reviewer", "github"],
  },
  files: {
    ...everywhere,
    ...skills(".claude/skills", {
      "pr-review":
        "1. Read the description, then the diff.\n2. Check that new behaviour has a test.\n3. List risks before style comments.",
      "accessibility-audit": "",
      changelog: "",
    }),
    ...skills(".agents/skills", { "release-notes": "" }),
    ...skills(".codex/skills", { "design-tokens": "" }),
    ".claude/agents/reviewer.md": doc(
      "reviewer",
      "Read the whole diff before writing a comment.",
    ),
    ".claude/commands/ship.md":
      "---\ndescription: Run the tests, then push\n---\n\nRun the tests, then push $ARGUMENTS\n",
    ".claude/settings.json": {
      hooks: {
        PostToolUse: [
          {
            matcher: "Edit|Write",
            hooks: [{ type: "command", command: "prettier --write ." }],
          },
        ],
      },
    },
    ".claude.json": {
      mcpServers: {
        ...servers,
        figma: { type: "http", url: "https://mcp.figma.com/mcp" },
      },
    },
    ".claude/CLAUDE.md": instructions(6),
    ".codex/AGENTS.md": instructions(5),
    ".gemini/GEMINI.md": instructions(3),
    ".copilot/copilot-instructions.md": instructions(2),
    ".config/opencode/AGENTS.md": instructions(4),
    "code/storefront/CLAUDE.md": "# Storefront\n\nUse pnpm.\n",
    "code/payments-api/AGENTS.md": "# Payments API\n\nUse cargo nextest.\n",
  },
});
furnish(right, {
  projects: ["srv/storefront"],
  groups: {
    Backend: ["db-migrations", "postgres"],
    Frontend: ["browser-testing"],
    "On call": ["incident-notes", "log-reader", "grafana", "disk-cleanup"],
    Release: ["changelog", "deploy-checks"],
    Review: ["pr-review", "commit-messages", "github"],
  },
  files: {
    ...everywhere,
    ...skills(".claude/skills", {
      changelog: "Group them under Added, Changed and Fixed.",
      "pr-review": "Read the diff and list risks.",
      "deploy-checks": "",
      "disk-cleanup": "",
    }),
    ".claude.json": { mcpServers: servers },
    "srv/storefront/CLAUDE.md": "# Storefront\n",
  },
});

function deploy({ home, execute }, group, harness, project) {
  const request = {
    action: "switch",
    target: { group, harness, project: project ? home + "/" + project : null },
    enable: true,
  };
  const { review, blocked } = execute(request);
  if (blocked?.length) return console.log(group, harness, blocked);
  execute({ ...request, review });
}
/** Add a resource to a collection. What has it already then needs an update. */
function organize({ execute }, name, group) {
  const { catalog, version, inventory } = execute({ action: "scan" });
  const { id } = inventory.items.find((item) => item.name === name);
  catalog.labels[id] = { groups: [group], tags: [], favorite: false };
  execute({ action: "save", catalog, version });
}
deploy(left, "Backend", "Gemini CLI");
deploy(left, "Backend", "Kilo Code", "code/payments-api");
deploy(left, "Frontend", "Antigravity");
deploy(left, "Frontend", "GitHub Copilot", "code/storefront");
deploy(right, "Backend", "Kiro");
organize(left, "api-errors", "Backend");
organize(left, "design-tokens", "Frontend");
organize(right, "api-errors", "Backend");
deploy(left, "Backend", "Codex");
deploy(left, "Backend", "OpenCode");
deploy(left, "Frontend", "Cursor");
deploy(left, "Release", "Codex");
deploy(left, "Review", "Codex");
deploy(left, "Review", "Gemini CLI");
deploy(left, "Review", "OpenCode");
for (const harness of ["Claude Code", "Cursor", "Gemini CLI"])
  deploy(left, "Frontend", harness, "code/storefront");
for (const harness of ["Claude Code", "Codex", "GitHub Copilot"])
  deploy(left, "Backend", harness, "code/payments-api");
deploy(right, "On call", "Codex");
deploy(right, "Backend", "Codex");
deploy(right, "Backend", "OpenCode");
deploy(right, "Review", "Codex");
for (const harness of ["Claude Code", "Codex", "OpenCode"])
  deploy(right, "Frontend", harness, "srv/storefront");
for (const harness of ["Claude Code", "Grok"])
  deploy(right, "Backend", harness, "srv/storefront");
const shared = {
  context7: `mcp:${left.home}/.claude.json#context7`,
  postgres: `mcp:${left.home}/.claude.json#postgres`,
};
for (const [id, mode] of [
  [shared.context7, "global"],
  [shared.postgres, "project"],
]) {
  const request = { action: "mcpmode", id, mode, idle: 300 };
  left.execute({ ...request, review: left.execute(request).review });
}

async function capture(name, clip) {
  if (only.length && !only.includes(name)) return;
  await page.mouse.move(0, 0);
  for (const colorScheme of ["light", "dark"]) {
    await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
    await page.waitForFunction(
      (theme) => document.documentElement.dataset.theme === theme,
      colorScheme,
    );
    await page.evaluate(() => document.fonts.ready);
    // Colors take a few frames to follow the theme.
    await page.waitForTimeout(200);
    await page.screenshot({
      clip: { x: 0, y: 0, ...page.viewportSize(), ...clip },
      path: `docs/assets/readme-${name}-${colorScheme}.png`,
      animations: "disabled",
    });
  }
  console.log(name);
}
try {
  await page.setViewportSize({ width: 1320, height: 742 });
  // The app asks for this once, when it opens.
  await page.addInitScript(() => {
    const { invoke } = window.__TAURI_INTERNALS__;
    window.__TAURI_INTERNALS__.invoke = async (cmd, params) => {
      const result = await invoke(cmd, params);
      if (params.request.action === "activity")
        Object.entries(result.items).forEach(([id, item], i) => {
          // Logs don't say when instructions were read.
          if (/(CLAUDE|AGENTS|GEMINI|instructions)\.md$/.test(id)) return;
          const ago = [0, 1, 0, 3, 2, 6][i % 6] * 86400000;
          item.last = new Date(Date.now() - ago).toISOString().slice(0, 10);
        });
      return result;
    };
  });
  await page.reload();
  await page.getByText("api-errors", { exact: true }).first().waitFor();
  // An edge, so that a picture doesn't run into a page of the same color.
  await page.addStyleTag({
    content:
      "body::after{content:'';position:fixed;inset:0;z-index:99999;border:1px solid var(--line);pointer-events:none}",
  });
  await capture("library");
  // What needs the network or a signed-in harness gets a made-up answer.
  const day = (ago) =>
    new Date(Date.now() - ago * 86400000).toISOString().slice(0, 10);
  const data = { shared, rows: sessions(day) };
  await page.evaluate(({ shared, rows }) => {
    const { invoke } = window.__TAURI_INTERNALS__;
    // The first result of each directory, then as many as a real search for
    // "frontend" gets from it.
    const found = {
      skills: [
        196,
        [
          "Skill",
          "frontend-design",
          "acme-labs/web-skills",
          "Plan a page's layout, type and color before writing it.",
          41200,
        ],
        [
          "Skill",
          "css-architecture",
          "acme-labs/web-skills",
          "Keep styles small, named and easy to remove.",
          12100,
        ],
      ],
      skillsmp: [
        50,
        [
          "Skill",
          "react-components",
          "northwind/agent-kit",
          "Build components with clear props and no hidden state.",
        ],
        [
          "Skill",
          "form-validation",
          "northwind/agent-kit",
          "Write errors that say what to fix, next to the field.",
        ],
      ],
      agentskills: [
        100,
        [
          "Skill",
          "accessibility-review",
          "contoso/frontend",
          "Find what a keyboard or screen reader can't reach.",
        ],
        [
          "Skill",
          "responsive-layouts",
          "contoso/frontend",
          "Make one layout work from a phone to a wide screen.",
        ],
      ],
      copilot: [
        3,
        [
          "Skill",
          "web-performance",
          "fabrikam/copilot-skills",
          "Find what slows a page down, starting with images and fonts.",
        ],
      ],
      plugins: [
        19,
        [
          "Plugin",
          "frontend-toolkit",
          "acme-labs/claude-plugins",
          "Skills, commands and hooks for building pages.",
        ],
      ],
      aitmpl: [
        9,
        [
          "Hook",
          "format-on-save",
          "northwind/templates",
          "Run Prettier on each file after an edit.",
        ],
      ],
      claudeskills: [
        23,
        [
          "Agent",
          "frontend-developer",
          "contoso/subagents",
          "Builds pages from a design and checks them in a browser.",
        ],
        [
          "Command",
          "new-component",
          "contoso/subagents",
          "Start a component with its styles and a test.",
        ],
      ],
      mcp: [
        6,
        [
          "MCP",
          "figma",
          "https://mcp.figma.com/mcp",
          "Read designs, components and variables from Figma.",
        ],
      ],
    };
    const search = (source) => {
      const [total, ...first] = found[source] ?? [0];
      return Array.from({ length: total }, (_, i) => {
        const [kind, name, from, description, installs] = first[i] ?? [
          first[0][0],
          `${source}-frontend-${i}`,
          first[0][2],
        ];
        return {
          name,
          description,
          installs,
          ...(kind === "MCP" ? { url: from } : { repo: from, path: name }),
          ...(kind !== "MCP" && kind !== "Skill" && { kind }),
        };
      });
    };
    const now = Math.floor(Date.now() / 1000);
    const limit = (minutes, percent, left) => {
      const passed = minutes * 60 - left;
      const projected = Math.round((percent * minutes * 60) / passed);
      return {
        minutes,
        percent,
        reset: now + left,
        ...(projected < 100
          ? { projected }
          : { runsOut: now + ((100 - percent) * passed) / percent }),
      };
    };
    const limits = (short, hours, long, days) => [
      limit(300, short, hours * 3600),
      limit(10080, long, days * 86400),
    ];
    const accounts = [
      {
        tool: "Codex",
        name: "alex@example.com",
        plan: "Plus",
        connected: true,
        canPark: true,
        actions: ["login", "logout"],
        savedAccounts: [{ name: "alex@acme.example" }],
        limits: limits(34, 2.6, 58, 3.2),
        resets: { count: 1, items: [{ expires: now + 9.3 * 86400 }] },
      },
      {
        tool: "Claude Code",
        name: "alex@acme.example",
        plan: "Max",
        connected: true,
        actions: ["login", "logout"],
        limits: limits(21, 4.1, 47, 5.4),
      },
      {
        tool: "GitHub Copilot",
        name: "alex-acme",
        plan: "Business",
        connected: true,
        actions: ["manage"],
      },
      { tool: "Gemini CLI", name: "alex@example.com", connected: true },
      { tool: "OpenCode", providers: ["OpenAI", "Google"] },
    ];
    window.__TAURI_INTERNALS__.invoke = async (cmd, params) => {
      const { action, source, mcp } = params.request ?? {};
      if (action === "search")
        return source
          ? {
              source,
              results: search(source),
              more: ["skillsmp", "agentskills"].includes(source),
            }
          : { results: search(mcp ? "mcp" : "skills") };
      if (action === "mcpstatus")
        return [
          [shared.context7, "global", ["Claude Code", "Cursor"], 97384, 5520],
          [shared.postgres, "project", ["Codex"], 73116, 790],
        ].map(([id, mode, clients, memoryKiB, uptime], i) => ({
          id,
          mode,
          clients,
          memoryKiB,
          uptime,
          pid: 1428 + i,
          cwd: mode === "global" ? "~" : "~/code/payments-api",
          instance: id,
        }));
      if (action === "accounts") return { accounts };
      if (action === "usage") return { rows };
      return invoke(cmd, params);
    };
  }, data);
  await go("Deploy", "Everywhere");
  await click("Connect build-server");
  await page.getByText("build-server", { exact: true }).first().waitFor();
  /** Takes the projects out of the grid, or puts them back. */
  const toggleProjects = async () => {
    await page.getByRole("combobox", { name: "Places in view" }).click();
    for (const place of ["payments-api", "storefront"])
      for (const option of await page
        .getByRole("option", { name: new RegExp(`^${place} `) })
        .all())
        await option.click();
    await page.keyboard.press("Escape");
  };
  await toggleProjects();
  // Every state a cell can have: on, off, update, provided and staged.
  await click("Frontend · This computer · Home · Codex · Off");
  await click("Frontend · build-server · Home · Codex · Off");
  await click("Frontend · This computer · Home · Cursor · On");
  await click("Backend · build-server · Home · Kiro · Update available");
  await page.locator("main:visible").evaluate((main) => {
    for (let e = main; e; e = e.parentElement) e.scrollTop = 0;
    for (const e of main.querySelectorAll("*")) e.scrollTop = 0;
  });
  await page.waitForTimeout(500);
  await capture("deploy");
  await toggleProjects();
  await click("Hide sidebar");
  // The header that stays in view is a copy on top of the real one.
  await page
    .getByRole("columnheader", { name: "Collection", exact: true })
    .click({ button: "right", force: true });
  for (const name of ["Release", "Review"])
    await page.getByRole("menuitemcheckbox", { name }).click();
  await page.keyboard.press("Escape");
  await page.setViewportSize({ width: 1320, height: 1080 });
  await page.waitForTimeout(500);
  await capture("places");
  await page.setViewportSize({ width: 1320, height: 742 });
  await click("Show sidebar");
  await click("Clear all");
  await go("Deploy", "Compare machines");
  await click("Compare now");
  await page.waitForTimeout(1500);
  await capture("compare");
  repository(left.home, "acme", "agent-setup", {
    "skills/feature-flags/SKILL.md": doc(
      "feature-flags",
      "Name the flag after what it turns on.\nWrite down who removes it, and when.",
      "Add a feature flag, and plan when to remove it.",
    ),
    "agents/dependency-check.md": doc(
      "dependency-check",
      "Look at who maintains it, its licence and its size.",
      "Checks a new dependency before it goes in.",
    ),
    "rigrune.json": JSON.stringify({
      format: 1,
      collections: {
        Team: {
          resources: ["Skill:feature-flags", "Agent:dependency-check.md"],
          harnesses: ["Claude Code", "Codex"],
        },
      },
    }),
  });
  await go("Library", "Git sync");
  await click("Connect repository");
  await page.getByLabel("Git repository").fill("acme/agent-setup");
  await click("Some");
  await page.getByRole("checkbox", { name: "Release" }).check();
  await click("Connect");
  await page.getByText("From the repository").waitFor();
  await page
    .locator("main:visible summary", { hasText: "feature-flags" })
    .click();
  await capture("sync");
  await go("Library", "MCP servers");
  await page.getByText("Running", { exact: true }).first().waitFor();
  await page.getByRole("row").filter({ hasText: "context7" }).click();
  await capture("mcp");
  await go("Discover");
  await page.getByLabel("Search marketplace").fill("frontend");
  await page.getByLabel("Search marketplace").press("Enter");
  await page.getByText("css-architecture", { exact: true }).first().waitFor();
  await capture("discover");
  await go("Usage", "Overview");
  await page.waitForTimeout(1500);
  await capture("usage");
  await go("Usage", "Context");
  await page.getByRole("button", { name: /^Claude Code/ }).click();
  await page.getByText("Loaded by Claude Code").waitFor();
  await capture("context");
  await go("Usage", "All accounts");
  await page.getByText("alex-acme").first().waitFor();
  await capture("accounts");
  forbid(left);
  await go("Deploy", "Permissions");
  await page.getByText("git push --force", { exact: true }).waitFor();
  await capture("permissions");
  configure(left);
  await go("Deploy", "Config");
  await page.getByText("Checkpoints", { exact: true }).waitFor();
  await click("Hide sidebar");
  await capture("config");
  await click("Show sidebar");
  notes(left.home, left.home + "/code");
  talks(left.home, left.home + "/code");
  await go("Sessions", "Memory");
  await page.getByText("Commit rules").click();
  await page.locator(".cm-content").waitFor();
  await settle(page, left.home);
  await capture("memory");
  await go("Sessions", "All sessions");
  await page.getByLabel("Search sessions").fill("coupon");
  await page.getByText("Checkout coupon bug").click();
  await page.getByText("All 42 checkout tests pass").waitFor();
  await capture("sessions");
  await trials(page);
  await go("Library", "All resources");
  // The list only draws the rows in view.
  await page.getByLabel("Search resources").fill("release-notes");
  await page
    .getByText("release-notes", { exact: true })
    .filter({ visible: true })
    .first()
    .click();
  await page.getByLabel("Search resources").fill("");
  await page.getByRole("button", { name: "More actions" }).first().click();
  await page.getByRole("menuitem", { name: "Test with prompts…" }).click();
  await page
    .getByLabel("Prompts")
    .fill(
      "Write the notes for version 2.4\nWhat changed since the last release?\nWhy does the build fail on main?",
    );
  await click("Start");
  await page
    .getByRole("button", { name: "Cursor: Didn’t open the skill" })
    .first()
    .click();
  await capture("test");
  await page.keyboard.press("Escape");
  await page.getByRole("dialog").waitFor({ state: "hidden" });
} finally {
  for (const f of cleanup) await f();
}
