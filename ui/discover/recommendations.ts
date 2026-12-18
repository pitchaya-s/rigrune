import { suggested } from "../library/organization.ts";
import type { Catalog, Snapshot } from "../lib/types";
import { entryKind, libraryName, publisher, type Entry } from "./catalog.ts";

type Inventory = Snapshot["inventory"];

export function owned(inventory: Inventory, entry: Entry) {
  const name = libraryName(entry);
  const kind = entryKind(entry);
  return inventory.items.find(
    (i) =>
      (i.name === name || inventory.declared_names?.[i.id] === name) &&
      i.kind === kind,
  );
}

// Only topic labels from the shared classifier can become search terms.
// Library names, tags, paths and descriptions stay on this device.
export function interests(inventory: Inventory, catalog: Catalog) {
  const scores = new Map<string, number>();
  for (const item of inventory.items) {
    if (item.kind !== "Skill" && item.kind !== "MCP") continue;
    const labels = catalog.labels[item.id];
    const tags = labels ? [...labels.tags, ...labels.groups] : [];
    for (const topic of suggested(item, tags)) {
      scores.set(topic, (scores.get(topic) ?? 0) + (labels?.favorite ? 3 : 1));
    }
  }
  return [...scores.keys()]
    .sort((a, b) => scores.get(b)! - scores.get(a)! || a.localeCompare(b))
    .slice(0, 2);
}

export type Candidates = { topic?: string; entries: Entry[] };

export function recommend(
  batches: Candidates[],
  inventory: Inventory,
  topics: string[],
) {
  const words = (name: string) =>
    name
      .toLowerCase()
      .split(/[^a-z0-9]+/)
      .filter(
        (word) =>
          word.length > 2 &&
          ![
            "the",
            "for",
            "and",
            "skill",
            "skills",
            "mcp",
            "agent",
            "server",
            "tools",
          ].includes(word),
      );
  // Match specific tools locally, even when they share a broad topic.
  const related = new Map<string, Set<string>>();
  for (const item of inventory.items) {
    if (item.kind !== "Skill" && item.kind !== "MCP") continue;
    for (const word of words(item.name)) {
      const names = related.get(word) ?? new Set<string>();
      names.add(item.name);
      related.set(word, names);
    }
  }
  const scored = batches
    .flatMap(({ topic, entries }) =>
      entries.flatMap((entry, index) => {
        if (owned(inventory, entry)) return [];
        // Restrict recommendations to portable HTTPS servers. Search still
        // exposes other registry entries along with their availability.
        if (
          !entry.repo &&
          (!entry.url?.startsWith("https://") || /[?#@{}\s]/.test(entry.url))
        )
          return [];
        const terms = new Set(words(entry.name));
        const matches = [
          ...new Set(
            [...terms].flatMap((word) => [...(related.get(word) ?? [])]),
          ),
        ];
        const score =
          topics.filter((t) => terms.has(t)).length * 2 +
          Math.min(2, matches.length) +
          (topic === topics[0] ? 1 : 0) +
          Math.log10(1 + (entry.installs ?? 0)) +
          1 / (index + 1);
        const reason = matches.length
          ? "Related to " + matches.slice(0, 2).join(" and ")
          : topic
            ? "More for " + topic
            : entry.repo
              ? "From " + (entry.sources?.[0] ?? "GitHub")
              : "From the MCP Registry";
        return [{ entry: { ...entry, topic, reason }, score }];
      }),
    )
    .sort(
      (a, b) => b.score - a.score || a.entry.name.localeCompare(b.entry.name),
    );
  // Leave room for different publishers and every kind of resource.
  const names = new Set<string>();
  const publishers = new Set<string>();
  const skills: Entry[] = [],
    documents: Entry[] = [],
    servers: Entry[] = [];
  for (const { entry } of scored) {
    const kind = entryKind(entry);
    const group =
      kind === "Skill" ? skills : kind === "MCP" ? servers : documents;
    const key =
      kind +
      ":" +
      libraryName(entry)
        .toLowerCase()
        .replace(/[-_]v\d+(?:[-_.].*)?$/, "");
    const source = publisher(entry).toLowerCase();
    if (group.length >= 18 || names.has(key) || publishers.has(source))
      continue;
    names.add(key);
    publishers.add(source);
    group.push(entry);
  }
  const ranked: Entry[] = [];
  while (skills.length || documents.length || servers.length) {
    ranked.push(
      ...skills.splice(0, 2),
      ...documents.splice(0, 1),
      ...servers.splice(0, 1),
    );
  }
  return ranked;
}
