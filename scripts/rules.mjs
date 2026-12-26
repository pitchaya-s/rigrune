import { mkdirSync, existsSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";

// The least each harness needs to count as set up.
const signs = {
  ".claude/settings.json": "{}\n",
  ".codex/config.toml": "",
  ".config/opencode/opencode.json": "{}\n",
  ".config/kilo/kilo.jsonc": "{}\n",
  ".copilot/config.json": "{}\n",
  ".cursor/cli-config.json": '{"permissions":{"allow":[],"deny":[]}}\n',
  ".gemini/antigravity-cli/settings.json": "{}\n",
  ".gemini/settings.json": "{}\n",
  ".grok/config.toml": "",
  ".kiro/settings/mcp.json": "{}\n",
};
const shared = {
  effort: "high",
  thinking: "on",
  approvals: "edits",
  sandbox: "on",
  credit: "off",
  telemetry: "off",
  memory: "on",
  checkpoints: "on",
  notifications: "on",
  theme: "dark",
};
const cli = ["Claude Code", "Codex", "OpenCode", "Gemini CLI"];
const most = [...cli, "Antigravity", "Kiro", "Kilo Code", "Grok"];
const rules = [
  ["git push --force", "block", [...most, "Cursor"]],
  ["git push", "ask", most],
  ["git reset --hard", "ask", cli],
  ["kubectl", "ask", ["Kiro", "Grok"]],
  ["kubectl delete", "block", [...cli, "Cursor", "Antigravity"]],
  ["npm publish", "ask", most],
  ["rm -rf", "block", [...most, "Cursor"]],
  ["terraform destroy", "block", [...cli, "Cursor", "Antigravity"]],
];

/** Give a home folder every harness, and some rules about commands. */
export function forbid({ home, execute }) {
  for (const [path, text] of Object.entries(signs)) {
    const file = home + "/" + path;
    if (existsSync(file)) continue;
    mkdirSync(dirname(file), { recursive: true });
    writeFileSync(file, text);
  }
  const changes = rules.flatMap(([command, decision, harnesses]) =>
    harnesses.map((harness) => ({ command, harness, decision })),
  );
  const request = { action: "permissions", operation: "set", changes };
  const { review, blocked } = execute(request);
  if (blocked.length) throw Error(blocked.join("\n"));
  execute({ ...request, review });
}

/** Write one config to every harness, with a few values of their own. */
export function configure({ execute }) {
  const changes = Object.entries(shared).map(([setting, value]) => ({
    setting,
    harness: null,
    value,
  }));
  changes.push(
    { setting: "effort", harness: "Codex", value: "medium" },
    { setting: "approvals", harness: "Grok", value: "auto" },
    { setting: "approvals", harness: "Cursor", value: "ask" },
  );
  const harnesses = [...most, "Cursor", "GitHub Copilot"];
  const request = { action: "config", operation: "set", changes, harnesses };
  const { review, blocked } = execute(request);
  if (blocked.length) throw Error(blocked.join("\n"));
  execute({ ...request, review });
}
