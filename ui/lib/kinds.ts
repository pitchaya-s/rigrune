/**
 * Resource types in the order every type filter shows them, with their
 * filter labels. Discover searches the first five. The rest are local files
 * with no online source, so only Library lists them.
 */
export const kinds = [
  ["Skill", "Skills"],
  ["MCP", "MCP"],
  ["Agent", "Agents"],
  ["Command", "Commands"],
  ["Hook", "Hooks"],
  ["Rule", "Rules"],
  ["Instructions", "Instructions"],
  ["Settings", "Settings"],
  ["Plugins", "Plugins"],
] as const;

/** Settings and plugin files belong to one harness and stay where they are. */
export const deployable = (kind: string) =>
  kind !== "Settings" && kind !== "Plugins";

export const kindOrder: string[] = kinds.map(([kind]) => kind);
export const kindLabels: Record<string, string> = Object.fromEntries(kinds);

/** The type of one resource, as shown beside its name. */
export const kindName = (kind: string) =>
  kind === "MCP" ? "MCP server" : kind;
