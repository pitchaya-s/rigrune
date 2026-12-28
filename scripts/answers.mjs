// Answers for what needs the network or a signed-in harness, in the pictures
// for the guides and the README.

/** What tests of a skill find. Real ones need sign-ins and use quota. */
export const trials = (page) =>
  page.evaluate(() => {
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

/** What the file of a project asks for, from repositories that don't exist. */
export const projectFile = (page, folder) =>
  page.evaluate((folder) => {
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
      // Without a base, the reply is the whole library instead of what changed.
      const whole = params.request?.action === "scan" ? { base: null } : {};
      const result = await invoke(cmd, { ...params, ...whole });
      if (params.request?.action === "scan")
        result.guide.ready = found.harnesses;
      return result;
    };
  }, folder);
