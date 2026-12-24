// Badges for the harnesses in the README. Made by shields.io and kept here,
// so that the README loads nothing from it.
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";

const dark = "2b3137";
const badges = [
  ["Claude Code", "claude", "d97757"],
  ["Codex", "codex", "4a55f5"],
  ["Cursor", "cursor", dark],
  ["Gemini CLI", "geminicli", "8e75b2"],
  ["GitHub Copilot", "githubcopilot", dark],
  ["OpenCode", "opencode", dark],
  ["Antigravity", "antigravity", "4285f4"],
  ["Kiro", "kiro", "9046ff"],
  ["Kilo Code", "kilocode", "f8f676", "#000"],
  ["Grok", "grok", dark],
];
const folder = "docs/assets/harnesses";
mkdirSync(folder, { recursive: true });
for (const [name, icon, color, ink = "#fff"] of badges) {
  const logo = readFileSync(
    `node_modules/@lobehub/icons-static-svg/icons/${icon}.svg`,
    "utf8",
  ).replaceAll("currentColor", ink);
  const query = new URLSearchParams({
    style: "for-the-badge",
    logo: "data:image/svg+xml;base64," + Buffer.from(logo).toString("base64"),
  });
  const label = encodeURIComponent(name);
  const badge = await fetch(
    `https://img.shields.io/badge/${label}-${color}?${query}`,
  );
  if (!badge.ok) throw Error(`${name}: ${badge.status}`);
  const file = name.toLowerCase().replaceAll(" ", "-") + ".svg";
  writeFileSync(`${folder}/${file}`, (await badge.text()) + "\n");
}
