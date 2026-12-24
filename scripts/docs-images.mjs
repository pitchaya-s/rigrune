// Run after npm run build and cargo build. All CLI state lives in the test fixture.
import { desktop } from "../tests/desktop/fixture.mjs";
import { forbid } from "./rules.mjs";
import { notes, settle } from "./notes.mjs";
import { sessions } from "./sessions.mjs";
import { repository } from "./repository.mjs";
import { mkdirSync, writeFileSync, rmSync } from "node:fs";
import { execFileSync } from "node:child_process";

const cleanup = [];
const { left, page, click } = await desktop({ after: (f) => cleanup.push(f) });
async function capture(name, target = page) {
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
    const height = {
      quickstart: 450,
      deploy: 520,
      sync: 640,
      settings: 595,
      permissions: 645,
      projects: 790,
      "shared-mcp": 520,
    }[name];
    const clip = height
      ? { ...(await target.boundingBox()), height }
      : undefined;
    await (clip ? page : target).screenshot({
      clip,
      path: `docs/assets/${name}-${colorScheme}.png`,
      animations: "disabled",
    });
  }
  console.log(name);
}
try {
  await page.setViewportSize({ width: 1160, height: 740 });
  const { catalog, version } = left.execute({ action: "scan" });
  rmSync(left.home + "/.kiro/skills/alpha", { recursive: true });
  catalog.groups = [];
  catalog.labels = {};
  left.execute({ action: "save", catalog, version });
  await page.reload();
  await page.getByText("Your library is empty").waitFor();
  await capture("install", page.locator("main:visible"));
  catalog.groups = ["Review demo", "Frontend", "Release"];
  const source = left.home + "/skills";
  const skills = [
    ["review-notes", "Review demo", "skills"],
    ["accessibility-audit", "Frontend", ".kiro/skills"],
    ["browser-testing", "Frontend", ".agents/skills"],
    ["changelog", "Release", ".claude/skills"],
    ["design-tokens", "Frontend", ".kiro/skills"],
    ["release-notes", "Release", ".agents/skills"],
    ["visual-regression", "Frontend", ".agents/skills"],
  ];
  catalog.sources = [source];
  for (const [name, group, folder] of skills) {
    const path = left.home + "/" + folder + "/" + name;
    mkdirSync(path, { recursive: true });
    writeFileSync(
      path + "/SKILL.md",
      `---\nname: ${name}\ndescription: ${name === "review-notes" ? "Summarize code review findings before a handoff." : "Project checks for " + name}\n---\n`,
    );
    catalog.labels[path] = {
      groups: [group],
      tags: [],
      favorite: name === "review-notes",
    };
  }
  left.execute({
    action: "save",
    catalog,
    version: left.execute({ action: "scan" }).version,
  });
  await page.reload();
  await page
    .getByText("accessibility-audit", { exact: true })
    .first()
    .waitFor();
  await click("Details panel");
  await capture("index");
  await page.locator("aside").getByTitle("Frontend", { exact: true }).click();
  await page.getByText("browser-testing", { exact: true }).first().click();
  await click("Change collection icon");
  const picker = page.getByRole("dialog", { name: "Choose collection icon" });
  await picker.getByLabel("Search icons").fill("React");
  await picker
    .locator('[data-resource-icon="react"] [style*="mask-image"]')
    .waitFor();
  await capture("collection-icon", picker);
  await click("React");
  await page
    .locator('header [data-collection-icon="react"] [style*="mask-image"]')
    .waitFor();
  await click("More actions");
  await page.getByRole("menuitem", { name: "Delete resource" }).click();
  const deletion = page.getByRole("dialog", { name: /^Delete / });
  await capture("delete-resource", deletion);
  await click("Cancel");
  await deletion.waitFor({ state: "hidden" });
  const activate = {
    action: "switch",
    target: { group: "Frontend", harness: "Claude Code", project: null },
    enable: true,
  };
  left.execute({ ...activate, review: left.execute(activate).review });
  await click("Rescan");
  await page.getByRole("button", { name: "Deployed", exact: true }).waitFor();
  await page.getByText("browser-testing", { exact: true }).first().click();
  await page.getByRole("list", { name: "Deployed through" }).waitFor();
  await page.setViewportSize({ width: 1160, height: 980 });
  await capture("library");
  await page.setViewportSize({ width: 1160, height: 740 });
  await click("Change collection icon");
  await click("Automatic");
  await picker.waitFor({ state: "hidden" });
  await page.keyboard.press("Control+,");
  await page.getByRole("combobox", { name: "UI size" }).waitFor();
  await capture("settings", page.locator("main:visible"));
  await click("Interface");
  await page
    .getByRole("switch", { name: "Confirm resource deletion" })
    .waitFor();
  await capture("interface", page.locator("main:visible"));
  await click("Deployment");
  await capture(
    "skill-sharing",
    page
      .locator("main:visible ul")
      .filter({ has: page.getByRole("switch") })
      .first(),
  );
  await click("Back");
  await click("Deploy & sync");
  await click("Review demo · This computer · Home · Codex · Off");
  await page.setViewportSize({ width: 1360, height: 740 });
  await capture("deploy", page.locator("main:visible"));
  await page.setViewportSize({ width: 1160, height: 740 });
  await click("Review 1 destination");
  await page.getByText("Review changes").waitFor();
  await page
    .getByText(/Live link/)
    .first()
    .waitFor();
  await capture("quickstart", page.locator("main:visible"));
  await click("Back to selection");

  repository(left.home, "acme", "agent-setup", {
    "skills/incident-notes/SKILL.md":
      "---\nname: incident-notes\ndescription: Write up an incident while it is fresh.\n---\n\nStart with what people saw, then the timeline.\n",
    "agents/oncall.md":
      "---\nname: oncall\ndescription: Looks into an alert.\n---\n\nRead the runbook first.\n",
    "rigrune.json": JSON.stringify({
      format: 1,
      collections: {
        "On call": {
          resources: ["Skill:incident-notes", "Agent:oncall.md"],
          harnesses: ["Claude Code"],
        },
      },
    }),
  });
  await click("Git");
  await click("Connect repository");
  await page.getByLabel("Git repository").fill("acme/agent-setup");
  await click("Some");
  await page.getByRole("checkbox", { name: "Frontend" }).check();
  await click("Connect");
  await page.getByText("From the repository").waitFor();
  await page
    .locator("main:visible summary", { hasText: "incident-notes" })
    .click();
  await capture("sync", page.locator("main:visible"));
  await click("Back to repositories");
  notes(left.home, left.home + "/code");
  await click("Memory");
  await page.getByText("Commit rules").click();
  await page.locator(".cm-content").waitFor();
  await settle(page, left.home);
  await capture("memory", page.locator("main:visible"));
  await click("Deploy & sync");
  await click("Machines");
  await click("Add machine");
  await page.getByLabel("Address").fill("dev@staging");
  await capture("machines", page.getByRole("dialog"));
  await click("Pairing code");
  await page
    .getByLabel("Pairing code")
    .fill(
      "RR1-AVoXwN5aF8DeAwoRGB8mLTQ7QklQV15lbHN6gYiPlp2kq7K5wMfO1dzj6vH4_wYNFBsiKTA3PkVMU1phaG92fYSLkpmgp661vAAWA2RldgwxOTIuMTY4LjEuMjAHc3RhZ2luZwAzAAAAC3NzaC1lZDI1NTE5AAAAIAABAgMEBQYHCAkKCwwNDg8QERITFBUWFxgZGhscHR4f",
    );
  await capture("pairing", page.getByRole("dialog"));
  await click("Cancel");
  await page.evaluate(() => {
    const invoke = window.__TAURI_INTERNALS__.invoke;
    window.__TAURI_INTERNALS__.invoke = async (cmd, params) => {
      const r = params.request;
      if (r.action === "search") {
        const results = [
          "frontend-testing",
          "frontend-layout",
          "frontend-a11y",
          "frontend-performance",
          "frontend-forms",
          "frontend-tokens",
        ].map((name, i) => ({
          name,
          repo: [
            "studio/web",
            "studio/web",
            "example/checks",
            "example/checks",
            "studio/web",
            "example/design",
          ][i],
          path: "skills/" + name,
          installs: 2600 - i * 320,
        }));
        return { source: r.source, results: r.mcp ? [] : results };
      }
      if (r.action === "accounts")
        return {
          accounts: [
            {
              tool: "Codex",
              name: "alex@example.test",
              plan: "Plus",
              connected: true,
              canPark: true,
              actions: ["login", "logout"],
              savedAccounts: [{ name: "work@example.test" }],
              limits: [{ minutes: 300, percent: 34 }],
            },
            {
              tool: "Claude Code",
              name: "studio@example.test",
              connected: true,
              plan: "Pro",
              actions: ["login", "logout"],
            },
            {
              tool: "GitHub Copilot",
              connected: true,
              name: "alex-studio",
              plan: "Pro",
              actions: ["manage"],
            },
            {
              tool: "OpenCode",
              providers: ["OpenAI", "Google"],
              sharesCodexAccount: true,
            },
            { tool: "Antigravity", name: "alex@example.test", connected: true },
          ],
        };
      if (r.action === "usage")
        return {
          rows: [18, 42, 28, 61, 34, 50, 38].flatMap((n, i) =>
            ["Codex", "Claude Code"].map((tool, j) => ({
              day: new Date(Date.now() - (6 - i) * 86400000)
                .toISOString()
                .slice(0, 10),
              tool,
              session: "session-" + i,
              project: "studio",
              model: j ? "claude-sonnet-5" : "gpt-5.5",
              tokens: {
                input: n * (j ? 400 : 900),
                output: n * 100,
                cached: n * 50,
                reasoning: n * 10,
                cost: 0,
              },
            })),
          ),
        };
      if (r.action === "versions")
        return {
          versions: [
            {
              tool: "Codex",
              version: "1.3.0",
              latest: "1.4.0",
              available: r.check,
              command: "codex update",
            },
            { tool: "Claude Code", version: "2.1.0", latest: "2.1.0" },
          ],
        };
      const result = await invoke(cmd, params);
      if (r.action === "scan")
        result.inventory.warnings = [
          "~/skills/layout/SKILL.md: Permission denied (os error 13)",
        ];
      return result;
    };
  });
  await click("Discover");
  await page.getByLabel("Search marketplace").fill("frontend");
  await page.getByLabel("Search marketplace").press("Enter");
  await page
    .getByText("frontend-performance", { exact: true })
    .first()
    .waitFor();
  await capture("discover");
  await click("Usage & accounts");
  await page.getByText("Codex", { exact: true }).first().waitFor();
  await capture("usage");
  await click("Accounts");
  await page.getByText("studio@example.test").first().waitFor();
  await capture("accounts");
  await page.getByRole("switch", { name: "Show harness details" }).click();
  await click("Check for updates");
  await page.getByText("Upgrade to 1.4.0").waitFor();
  await capture("versions");
  await page.getByRole("button", { name: /^All resources/ }).click();
  await click("Rescan");
  await page.locator('[title="Scan notices"] small').waitFor();
  await page.locator('[title="Scan notices"]').click();
  await capture("troubleshooting", page.getByRole("dialog"));
  await page.keyboard.press("Escape");
  await page.getByRole("dialog").waitFor({ state: "hidden" });
  // The review only shows in a terminal, which `script` stands in for.
  const inTerminal = (command) =>
    execFileSync("script", ["-qec", "target/debug/" + command, "/dev/null"], {
      encoding: "utf8",
      env: {
        HOME: left.home,
        XDG_DATA_HOME: left.home + "/data",
        PATH: "/usr/bin",
      },
      input: "y\n",
    });
  const command = "rigrune deploy Frontend codex gemini";
  const output = inTerminal(command)
    .replaceAll("\r", "")
    // The answer is echoed before the question.
    .replace(/^y\n/, "")
    .replace("[y/N] ", "[y/N] y\n");
  inTerminal("rigrune undo");
  await page.evaluate(
    (text) => {
      const terminal = document.createElement("pre");
      terminal.id = "terminal";
      terminal.style.cssText =
        "position:fixed;inset:0 auto auto 0;z-index:99999;margin:0;padding:30px;font:16px/1.5 monospace;background:var(--surface);color:var(--ink);width:max-content;white-space:pre;";
      terminal.textContent = text.trim();
      document.body.append(terminal);
    },
    "$ " + command + "\n" + output,
  );
  await capture("commands", page.locator("#terminal"));

  const file = source + "/.mcp.json";
  writeFileSync(
    file,
    JSON.stringify(
      {
        mcpServers: {
          "docs-lookup": { command: "docs-lookup" },
          playwright: { command: "playwright-mcp" },
          "repo-search": { command: "repo-search" },
        },
      },
      null,
      2,
    ),
  );
  const cursor = left.home + "/.cursor";
  mkdirSync(cursor, { recursive: true });
  writeFileSync(
    cursor + "/mcp.json",
    JSON.stringify({
      mcpServers: { "docs-search": { command: "docs-lookup" } },
    }),
  );
  const group = "Documentation";
  const id = "mcp:" + file + "#docs-lookup";
  const current = left.execute({ action: "scan" });
  current.catalog.groups.push(group);
  current.catalog.labels[id] = { groups: [group], tags: [], favorite: false };
  left.execute({
    action: "save",
    catalog: current.catalog,
    version: current.version,
  });
  const apply = (request) =>
    left.execute({ ...request, review: left.execute(request).review });
  apply({
    action: "mcpmode",
    id: "mcp:" + file + "#repo-search",
    mode: "project",
    idle: 300,
  });
  const clients = ["Codex", "Gemini CLI"];
  for (const harness of clients) {
    apply({
      action: "switch",
      target: { group, harness, project: null },
      enable: true,
    });
  }
  await page.setViewportSize({ width: 1160, height: 960 });
  await page.reload();
  await page
    .getByRole("navigation", { name: "Main navigation" })
    .getByRole("button", { name: "MCP servers" })
    .click();
  await page.getByRole("row").filter({ hasText: "docs-lookup" }).click();
  const pane = page.getByRole("complementary", { name: "MCP server details" });
  await pane.getByRole("checkbox", { name: /docs-search/ }).check();
  await capture("shared-mcp-matches", pane);
  await click("Reset");
  await pane.getByRole("button", { name: /Shared globally/ }).click();
  await capture("shared-mcp-mode", pane);

  // Keep process counts and memory reproducible without launching external tools.
  await page.evaluate(
    ({ id, clients }) => {
      const invoke = window.__TAURI_INTERNALS__.invoke;
      window.__TAURI_INTERNALS__.invoke = async (cmd, params) =>
        params.request.action === "mcpstatus"
          ? [
              {
                id,
                clients,
                pid: 1428,
                memoryKiB: 81920,
                mode: "global",
                cwd: "~",
                uptime: 135,
                instance: "demo",
              },
            ]
          : invoke(cmd, params);
    },
    { id, clients },
  );
  await click("Review changes");
  await click("Apply changes");
  await page.getByText("Running", { exact: true }).waitFor();
  await page.getByRole("cell", { name: "Shared globally" }).waitFor();
  await capture("shared-mcp", page.locator("main:visible"));
  await page.evaluate(() => {
    const invoke = window.__TAURI_INTERNALS__.invoke;
    window.__TAURI_INTERNALS__.invoke = async (cmd, params) => {
      if (params.request.action !== "mcpdoctor") return invoke(cmd, params);
      return params.request.test
        ? {
            protocol: "2025-11-25",
            elapsedMs: 186,
            tools: ["find_reference", "list_sections", "search_docs"],
          }
        : {
            cwd: "~",
            executable: "/usr/bin/docs-lookup",
            command: "docs-lookup --stdio",
            review: "sample",
          };
    };
  });
  await page.getByRole("row").filter({ hasText: "docs-lookup" }).click();
  await click("Test connection");
  await page.setViewportSize({ width: 1160, height: 624 });
  await pane.getByText("search_docs").scrollIntoViewIfNeeded();
  await capture("shared-mcp-diagnostics", pane);
  await page.setViewportSize({ width: 1280, height: 640 });
  await click("Edit config");
  await pane.locator(".cm-editor").waitFor();
  await capture("shared-mcp-file", page.locator("main:visible"));

  forbid(left);
  // Wide enough for every harness.
  await page.setViewportSize({ width: 1280, height: 740 });
  await page.getByRole("button", { name: /^Deploy & sync/ }).click();
  await click("Permissions");
  await page.getByText("git push --force", { exact: true }).waitFor();
  await capture("permissions", page.locator("main:visible"));

  sessions(left.home, left.home + "/code");
  await click("Sessions");
  await page.getByLabel("Search sessions").fill("coupon");
  await page.getByText("Checkout coupon bug").click();
  await page.getByText("All 42 checkout tests pass").waitFor();
  await capture("sessions", page.locator("main:visible"));

  // Real tests need sign-ins and use quota.
  await page.evaluate(() => {
    const invoke = window.__TAURI_INTERNALS__.invoke;
    const opens = {
      "Write the notes for version 2.4": [1, 1, 1, 1, 1, 1],
      "What changed since the last release?": [1, 1, 1, 0, 1, 1],
      "Why does the build fail on main?": [0, 0, 0, 0, 0, 0],
    };
    const names = [
      ["Codex", true],
      ["Claude Code", true],
      ["OpenCode", true],
      ["Cursor", true],
      ["GitHub Copilot", true],
      ["Gemini CLI", true],
    ];
    window.__TAURI_INTERNALS__.invoke = async (cmd, params) => {
      const { action, operation, harness, prompt } = params.request ?? {};
      if (action !== "trial") return invoke(cmd, params);
      if (operation === "harnesses")
        return { harnesses: names.map(([name, has]) => ({ name, has })) };
      const at = names.findIndex(([name]) => name === harness);
      return opens[prompt][at]
        ? { opened: true, seconds: 4 + at }
        : {
            opened: false,
            seconds: 9 + at,
            said: "This folder has no Git history, so I can’t compare it with the last release. Open the project folder and ask again, or tell me the two versions.",
          };
    };
  });
  await page.getByRole("button", { name: /^All resources/ }).click();
  await page.getByText("release-notes", { exact: true }).first().click();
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
  await capture("skill-test", page.getByRole("dialog"));
  await page.keyboard.press("Escape");
  await page.getByRole("dialog").waitFor({ state: "hidden" });

  // The repositories are made up, so the answer is too.
  await page.evaluate((folder) => {
    const invoke = window.__TAURI_INTERNALS__.invoke;
    const item = (kind, name, from, commit, state = "new") => ({
      kind,
      name,
      from,
      commit,
      state,
    });
    const [web, checks] = ["4be17a90c2d3", "91d0c6e8a7f5"];
    const found = {
      folder,
      name: "storefront",
      group: "storefront",
      shared: false,
      exists: false,
      harnesses: ["Codex", "Claude Code"],
      items: [
        item("Skill", "browser-testing", "studio/web", web),
        item("Skill", "design-tokens", "studio/web", web),
        item("Skill", "accessibility-audit", "example/checks", checks),
        item("Skill", "house-style", null, null),
        item("Command", "ship.md", null, null),
        item("MCP", "docs-search", null, null),
      ],
      removed: [],
      left: [
        {
          name: "tone.instructions.md",
          why: "RigRune doesn't install instructions. apm compile adds them to AGENTS.md and CLAUDE.md",
          kept: false,
        },
      ],
      can: [
        {
          what: "Adds an MCP server",
          notable: false,
          brief: false,
          more: 0,
          found: [
            {
              file: ".mcp.json",
              text: "docs-search: npx -y docs-search-mcp@1.2.0",
              notable: false,
            },
          ],
        },
        {
          what: "Has files an agent could run",
          notable: false,
          brief: true,
          more: 0,
          found: ["scripts/serve.py", "scripts/contrast.mjs"].map((text) => ({
            file: text,
            text,
            notable: false,
          })),
        },
      ],
      files: [],
      blocked: false,
      changes: true,
      review: "sample",
    };
    window.__TAURI_INTERNALS__.invoke = async (cmd, params) => {
      if (params.request?.action === "project") return found;
      const result = await invoke(cmd, params);
      if (params.request?.action === "scan")
        result.guide.ready = found.harnesses;
      return result;
    };
  }, left.home + "/code/storefront");
  await page.setViewportSize({ width: 1160, height: 900 });
  await click("Rescan");
  await click("Discover");
  await click("Project setup");
  await page
    .getByLabel(/^(Project folder|Another project)$/)
    .fill("~/code/storefront");
  await click("Review");
  await page.getByText("What it asks for").waitFor();
  await capture("projects", page.locator("main:visible"));
} finally {
  for (const f of cleanup) await f();
}
