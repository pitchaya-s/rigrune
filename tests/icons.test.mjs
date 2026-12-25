import test from "node:test";
import assert from "node:assert/strict";
import { loadGlyph, entries } from "../scripts/icon-library.mjs";
import {
  iconById,
  icons,
  searchIcons,
  resolveIcon,
} from "../ui/components/resources/icons.ts";

test("icon matching prefers brands within names, then specific topics and resource types", () => {
  for (const [name, id] of Object.entries({
    "react-best-practices": "react",
    "playwright-testing": "testing",
    "frontend-design": "layout",
    "security-audit": "security",
    "rust-refactor-helper": "rust",
    "api-documentation": "docs",
    OpenClaw: "openclaw",
    "GitHub-Copilot": "copilot",
    interactive: "skill",
    "webapp-testing": "testing",
    "GitHub-Actions": "githubactions",
    "aws-s3": "aws",
    GoogleCloudPlatform: "googlecloud",
    ReactBestPractices: "react",
    "security-scan": "security",
    dockerfile: "docker",
    "data-analysis": "analytics",
    pptx: "slides",
    "swift-ui": "swift",
    "Next.js-deploy": "nextdotjs",
    "pytorch-model": "pytorch",
    "claude-code": "claudecode",
    "machine-learning": "ai",
    "sql-migrations": "database",
    "api-review": "review",
    "Cloudflare-Workers": "cloudflareworkers",
    OpenRouter: "openrouter",
    "C++": "cplusplus",
    python3: "python",
    "Next.js": "nextdotjs",
    "supabase-postgres": "supabase",
  }))
    assert.equal(resolveIcon({ kind: "Skill", name }).id, id, name);
  for (const [kind, id] of Object.entries({
    Skill: "skill",
    Agent: "agent",
    Instructions: "instructions",
    Command: "command",
    Plugins: "plugins",
    Rule: "rule",
    MCP: "server",
    Hook: "hooks",
    Settings: "settings",
  }))
    assert.equal(
      resolveIcon({
        kind,
        name: "unknown",
        description: kind === "Skill" ? "" : "server config",
      }).id,
      id,
    );
});
test("icons use source metadata, ignore hosting domains and tolerate unknown overrides", () => {
  const item = {
    kind: "Skill",
    name: "alpha",
    id: "one",
    path: "/bundle/alpha",
  };
  const catalog = {
    labels: { one: { icon: "old-icon" } },
    origins: { "/bundle": "org/docker-tools@abc" },
  };
  assert.equal(resolveIcon(item, catalog).id, "docker");
  assert.equal(
    resolveIcon({ ...item, description: "Uses TypeScript" }).id,
    "typescript",
  );
  assert.equal(
    resolveIcon({ ...item, description: "https://github.com/org/alpha" }).id,
    "skill",
  );
  assert.equal(
    resolveIcon({ ...item, publisher: "mcp.figma.com" }).id,
    "figma",
  );
  assert.equal(
    resolveIcon({ ...item, repo: "vercel-labs/agent-skills" }).id,
    "vercel",
  );
});

test("every library entry has a unique picker choice and a working saved override", async () => {
  const item = { name: "react", id: "one", kind: "Skill" };
  assert.equal(icons.length, entries.length);
  assert.equal(new Set(icons.map((icon) => icon.id)).size, icons.length);
  assert.equal(new Set(icons.map((icon) => icon.label)).size, icons.length);
  assert.equal(new Set(searchIcons("")).size, icons.length);
  for (const icon of icons) {
    assert.equal(
      resolveIcon(item, { labels: { one: { icon: icon.id } } }),
      icon,
    );
    assert.match(await loadGlyph(icon.index), /<svg\b/);
  }
  assert.equal(
    resolveIcon(item, { labels: { one: { icon: "playwright" } } }).id,
    "testing",
  );
  assert.equal(
    resolveIcon(item, { labels: { one: { icon: "hermes" } } }).label,
    "Hermes Agent",
  );
  assert.equal(
    resolveIcon(item, { labels: { one: { icon: "copilot" } } }).label,
    "GitHub Copilot",
  );
});

test("search, tag matching and file defaults", () => {
  assert.equal(searchIcons("k8s")[0].id, "kubernetes");
  assert.equal(searchIcons("playwright")[0].id, "testing");
  assert.equal(searchIcons("C++")[0].id, "cplusplus");
  // Lucide calls it eighth-notes now.
  assert.equal(iconById("lucide:music"), iconById("lucide:eighth-notes"));
  assert.equal(
    searchIcons("openai").some((icon) => icon.source === "Lobe"),
    true,
  );
  assert.equal(
    resolveIcon({ kind: "Settings", name: "mcp-config.json" }).id,
    "settings",
  );
  assert.equal(
    resolveIcon({ kind: "Instructions", name: "AGENTS.md" }).id,
    "instructions",
  );
  assert.equal(
    resolveIcon(
      { kind: "Skill", name: "alpha", id: "one" },
      { labels: { one: { tags: ["redis"] } } },
    ).id,
    "redis",
  );
});
