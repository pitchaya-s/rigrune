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

/**
 * What people call a resource. Agents and commands are used by name, as in
 * `/deploy`, so their file endings stay out of the way.
 */
export const displayName = ({ name, kind }: { name: string; kind: string }) =>
  kind === "Agent" || kind === "Command"
    ? name.replace(/(\.(agent|prompt))?\.(md|toml|json|ya?ml)$/i, "")
    : name;

/** The same, for the resource with this ID, or the ID when it is gone. */
export const nameOf = (
  resources: Map<string, { name: string; kind: string }>,
  id: string,
) => {
  const found = resources.get(id);
  return found ? displayName(found) : id;
};

/** The type of one resource, as shown beside its name. */
export const kindName = (kind: string) =>
  kind === "MCP" ? "MCP server" : kind;
