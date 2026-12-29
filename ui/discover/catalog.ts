export type Entry = {
  name: string;
  description?: string;
  repo?: string;
  installs?: number;
  url?: string;
  /** How to run an MCP server that has no address, or what one asks for. */
  setup?: Setup | null;
  title?: string;
  sources?: string[];
  topic?: string;
  reason?: string;
  /** How many public projects have it, such as "18% with React". */
  share?: string;
  path?: string;
  revision?: string;
  /** Set for all but skills and MCP servers. Skills have a repo and no kind. */
  kind?: DocumentKind | "Plugin";
};

export type Setup = {
  config: {
    command?: string;
    args?: string[];
    env?: Record<string, string>;
    url?: string;
    headers?: Record<string, string>;
  };
  variables: {
    name: string;
    description?: string | null;
    required: boolean;
    secret: boolean;
  }[];
};
export type DocumentKind = "Agent" | "Command" | "Hook";
export type EntryKind = "Skill" | DocumentKind | "Plugin" | "MCP";
export const kindNames: Record<EntryKind, string> = {
  Skill: "Skill",
  Agent: "Agent",
  Command: "Command",
  Hook: "Hook",
  Plugin: "Plugin",
  MCP: "MCP server",
};
export function entryKind(entry: Entry): EntryKind {
  return entry.kind ?? (entry.repo ? "Skill" : "MCP");
}
export type Kinds = Record<string, DocumentKind>;
/** What a set of repository paths holds: skills, agents, commands, hooks or items. */
export function pathsNoun(paths: string[], kinds: Kinds = {}) {
  const found = new Set(paths.map((p) => kinds[p] ?? "Skill"));
  return found.size === 1
    ? [...found][0].toLowerCase() + (paths.length === 1 ? "" : "s")
    : paths.length === 1
      ? "item"
      : "items";
}
/** The name a library gives an installed entry. */
export function libraryName(entry: Entry) {
  const kind = entryKind(entry);
  return kind === "MCP"
    ? serverName(entry)
    : kind === "Agent" || kind === "Command"
      ? entry.name + ".md"
      : entry.name;
}

export function serverName(entry: Entry) {
  const parts = entry.name.split("/");
  const last = parts.at(-1)!;
  return (last === "mcp" && parts.length > 1 ? parts.at(-2)! : last).replace(
    /[^A-Za-z0-9_.-]/g,
    "-",
  );
}
export function publisher(entry: Entry) {
  if (entry.repo) return entry.repo;
  try {
    return new URL(entry.url!).hostname;
  } catch {
    return entry.name.split("/")[0];
  }
}

/** What the library calls the skill in a folder. `skill` alone says nothing, so
 * such a folder takes the name above it. */
export function folderName(repo: string, path: string) {
  const parts = `${repo}/${path}`
    .split("/")
    .filter((part) => part && part !== ".")
    .reverse();
  const named = parts.find(
    (part, i) => !/^skills?$/.test(part) && (i === 0 || !part.startsWith(".")),
  );
  return named ?? parts[0];
}

export function repositoryEntries(
  repo: string,
  revision: string,
  paths: string[],
  kinds: Kinds = {},
): Entry[] {
  return paths.map((path) => {
    const kind = kinds[path];
    // Every plugin names its hooks `hooks/hooks.json`. The library calls them
    // after the plugin.
    const owner =
      kind === "Hook" ? path.replace(/\/?hooks\/hooks\.json$/, "") : path;
    const name = folderName(repo, owner);
    return {
      repo,
      revision,
      path,
      ...(kind && { kind }),
      name: kind ? name.replace(/\.(md|json)$/, "") : name,
      description: path === "." ? "Repository root" : path,
    };
  });
}

export function similarSkills(entry: Entry, matches: Entry[], limit: number) {
  const terms = (e: Entry) =>
    new Set(
      e.name
        .toLowerCase()
        .split(/[^a-z0-9]+/)
        .filter(
          (word) =>
            word.length > 1 &&
            ![
              "skill",
              "skills",
              "agent",
              "agents",
              "command",
              "commands",
            ].includes(word),
        ),
    );
  const keywords = terms(entry);
  return matches
    .filter(
      (item) =>
        item.repo &&
        item.repo !== entry.repo &&
        entryKind(item) === entryKind(entry),
    )
    .map((item) => ({
      item,
      score:
        Number(!!entry.topic && entry.topic === item.topic) +
        [...terms(item)].filter((word) => keywords.has(word)).length,
    }))
    .filter(({ score }) => score > 0)
    .sort((a, b) => b.score - a.score)
    .slice(0, limit)
    .map(({ item }) => item);
}

// Interleave pages so smaller directories also appear near the top. The
// same published skill can be indexed by name alone or by GitHub folder.
export function mergeResults(previous: Entry[], pages: Entry[][]) {
  const found = new Map<string, Entry>();
  function add(entry: Entry) {
    const key = JSON.stringify([
      entry.repo?.toLowerCase(),
      entry.kind,
      entry.name,
      entry.url,
    ]);
    const old = found.get(key);
    if (!old) {
      found.set(key, entry);
      return;
    }
    found.set(key, {
      ...old,
      path: old.path ?? entry.path,
      setup: old.setup ?? entry.setup,
      description: old.description || entry.description,
      installs: old.installs ?? entry.installs,
      sources: [...new Set([...(old.sources ?? []), ...(entry.sources ?? [])])],
    });
  }
  previous.forEach(add);
  const length = Math.max(0, ...pages.map((page) => page.length));
  for (let i = 0; i < length; i++)
    for (const page of pages) if (page[i]) add(page[i]);
  return [...found.values()];
}
