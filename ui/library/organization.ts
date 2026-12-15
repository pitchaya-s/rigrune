import type { Catalog, Labels, Resource } from "../lib/types";
const rules: [string, RegExp][] = [
  [
    "frontend",
    /\b(react|css|frontend|tailwind|angular|vue|svelte|web design|ui|figma)\b/i,
  ],
  ["backend", /\b(backend|graphql|grpc|api|server)\b/i],
  [
    "database",
    /\b(database|postgres|postgresql|sql|sqlite|redis|mysql|supabase)\b/i,
  ],
  [
    "testing",
    /\b(tests?|testing|playwright|pytest|jest|vitest|cypress|selenium)\b/i,
  ],
  [
    "infrastructure",
    /\b(kubernetes|terraform|docker|aws|deployment|ci|devops)\b/i,
  ],
  ["research", /\b(papers?|arxiv|research|citations?|literature)\b/i],
  ["writing", /\b(markdown|docs?|documentation|writing)\b/i],
  ["rust", /\b(rust|cargo|rustc|rustup)\b/i],
  ["python", /\b(python|django|flask|fastapi)\b/i],
  ["design", /\b(figma|design|typography|wireframe|icons?|palette)\b/i],
  ["accessibility", /\b(accessibility|a11y|wcag|aria)\b/i],
  ["git", /\b(git|github|gitlab|pull request)\b/i],
];
function topics(r: Resource, tags: string[]) {
  // Only skill descriptions come from the source. Other descriptions describe
  // how to inspect a file and would match unrelated rules such as "server".
  const fields = [r.name, ...tags.map((tag) => "#" + tag)];
  if (r.kind === "Skill") fields.push(r.description);
  return rules.flatMap(([topic, rule]) => {
    for (const field of fields) {
      const term = field.replace(/[-_.]/g, " ").match(rule)?.[0];
      if (term) return [{ topic, term }];
    }
    return [];
  });
}
export function suggested(r: Resource, tags: string[] = []) {
  return topics(r, tags).map((match) => match.topic);
}
export type Filter = {
  query: string;
  kind: string;
  reader: string;
  location?: string;
};
export function readersAt(item: Resource, location?: string) {
  if (!location) return item.readers;
  return (
    item.locations?.[location] ?? (item.scope === location ? item.readers : [])
  );
}
export function matches(item: Resource, labels: Labels, filter: Filter) {
  if (filter.kind !== "All" && item.kind !== filter.kind) return false;
  const readers = readersAt(item, filter.location);
  if (!readers.length || (filter.reader && !readers.includes(filter.reader)))
    return false;
  if (!filter.query.trim()) return true;
  const text = [
    item.name,
    item.path,
    item.description,
    item.scope,
    ...readers,
    ...Object.keys(item.locations ?? {}),
    ...(item.links ?? []),
    ...labels.tags,
    ...labels.groups,
  ]
    .join(" ")
    .toLowerCase();
  return filter.query
    .trim()
    .toLowerCase()
    .split(/\s+/)
    .every((q) =>
      q.startsWith("#")
        ? labels.tags.some((tag) => tag.toLowerCase() === q.slice(1))
        : text.includes(q),
    );
}
export function duplicateNames(items: Resource[]) {
  const matches = new Map<string, Resource[]>();
  for (const r of items) {
    if (!["Skill", "MCP", "Agent", "Rule", "Command"].includes(r.kind))
      continue;
    const key = r.kind + ":" + r.name.toLowerCase().replace(/[-_. ]/g, "");
    const rows = matches.get(key) ?? [];
    rows.push(r);
    matches.set(key, rows);
  }
  const result = new Map<string, Resource[]>();
  for (const rows of matches.values())
    if (rows.length > 1) for (const r of rows) result.set(r.id, rows);
  return result;
}

export type Proposal = {
  title: string;
  group: string;
  rows: { item: Resource; reason: string }[];
  included: Set<string>;
};

// Suggestions are a draft. Only explicitly reviewed memberships enter the catalog.
export function propose(items: Resource[], catalog: Catalog): Proposal[] {
  const sections = new Map<string, Proposal>();
  const add = (
    title: string,
    destination: string,
    item: Resource,
    reason: string,
  ) => {
    let section = sections.get(title);
    if (!section) {
      const paths = catalog.groups.filter(
        (g) => g.split("/").at(-1)?.toLowerCase() === destination.toLowerCase(),
      );
      const exact = catalog.groups.find(
        (g) => g.toLowerCase() === destination.toLowerCase(),
      );
      const group =
        exact ??
        (paths.length === 1 ? paths[0] : paths.length > 1 ? "" : destination);
      section = { title, group, rows: [], included: new Set() };
      sections.set(title, section);
    }
    section.rows.push({ item, reason });
    section.included.add(item.id);
  };
  for (const item of items) {
    const meta = catalog.labels[item.id] ?? {
      favorite: false,
      tags: [],
      groups: [],
    };
    if (meta.groups.length || !["Skill", "MCP"].includes(item.kind)) continue;
    for (const [key, filter] of Object.entries(catalog.filters)) {
      if (matches(item, meta, filter))
        add(
          "Saved filter · " + key,
          key,
          item,
          [filter.kind, filter.reader, filter.location, filter.query]
            .filter(Boolean)
            .join(" · "),
        );
    }
    for (const { topic, term } of topics(item, meta.tags)) {
      const name = topic[0].toUpperCase() + topic.slice(1);
      add(name, name, item, term);
    }
  }
  return [...sections.values()].sort(
    (a, b) => b.rows.length - a.rows.length || a.title.localeCompare(b.title),
  );
}

export function organizeDraft(catalog: Catalog, proposals: Proposal[]) {
  const groups = new Set(catalog.groups);
  for (const proposal of proposals) {
    const group = proposal.group.trim();
    if (!group || !proposal.included.size) continue;
    const parts = group.split("/");
    for (let i = 1; i <= parts.length; i++)
      groups.add(parts.slice(0, i).join("/"));
    for (const id of proposal.included) {
      const meta = (catalog.labels[id] ??= {
        favorite: false,
        tags: [],
        groups: [],
      });
      if (!meta.groups.includes(group)) meta.groups.push(group);
    }
  }
  catalog.groups = [...groups];
}
