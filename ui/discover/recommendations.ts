import { suggested } from "../library/organization.ts";
import {
  assignmentSkills,
  type Catalog,
  type Resource,
  type Snapshot,
} from "../lib/types.ts";
import { entryKind, libraryName, publisher, type Entry } from "./catalog.ts";

type Inventory = Snapshot["inventory"];

const libraries = new WeakMap<Inventory, Map<string, Resource>>();
function libraryOf(inventory: Inventory) {
  let found = libraries.get(inventory);
  if (!found) {
    found = new Map();
    for (const item of inventory.items)
      for (const name of [item.name, inventory.declared_names?.[item.id]]) {
        const key = item.kind + "\n" + name;
        if (name && !found.has(key)) found.set(key, item);
      }
    libraries.set(inventory, found);
  }
  return found;
}

export const owned = (inventory: Inventory, entry: Entry) =>
  libraryOf(inventory).get(entryKind(entry) + "\n" + libraryName(entry));

/** What harnesses load. Most of a large library says little about someone, so
 * it only counts when nothing is in use. */
export function inUse({ inventory, assignments }: Snapshot): Inventory {
  const deployed = new Set(
    assignments.flatMap((a) => [...assignmentSkills(a).current]),
  );
  const items = inventory.items.filter(
    (item) =>
      deployed.has(item.id) ||
      !["Source", "Managed", "Paused"].includes(item.scope),
  );
  return items.length ? { ...inventory, items } : inventory;
}

const classified = new WeakMap<Resource, { tags: string; topics: string[] }>();
/** Changing one label shouldn't classify the whole library again. */
function topicsOf(item: Resource, labels: string[]) {
  const tags = labels.join("\n");
  const known = classified.get(item);
  if (known?.tags === tags) return known.topics;
  const topics = suggested(item, labels);
  classified.set(item, { tags, topics });
  return topics;
}

// Only topic labels from the shared classifier can become search terms.
// Library names, tags, paths and descriptions stay on this device.
export function interests(inventory: Inventory, catalog: Catalog) {
  const scores = new Map<string, number>();
  for (const item of inventory.items) {
    if (item.kind !== "Skill" && item.kind !== "MCP") continue;
    const labels = catalog.labels[item.id];
    const tags = labels ? [...labels.tags, ...labels.groups] : [];
    for (const topic of topicsOf(item, tags)) {
      scores.set(topic, (scores.get(topic) ?? 0) + (labels?.favorite ? 3 : 1));
    }
  }
  return [...scores.keys()]
    .sort((a, b) => scores.get(b)! - scores.get(a)! || a.localeCompare(b))
    .slice(0, 2);
}

const plain = new Set(
  (
    "the for and with skill skills mcp agent server tools best practices " +
    "guide expert pro high code project create setup core"
  ).split(" "),
);
const words = (name: string) =>
  name
    .toLowerCase()
    .split(/[^a-z0-9]+/)
    .filter((word) => word.length > 2 && !plain.has(word));

const relations = new WeakMap<Inventory, Map<string, Set<string>>>();
/** Match specific tools locally, even when they share a broad topic. */
function relatedTo(inventory: Inventory) {
  let related = relations.get(inventory);
  if (!related) {
    related = new Map();
    for (const item of inventory.items) {
      if (item.kind !== "Skill" && item.kind !== "MCP") continue;
      for (const word of words(item.name)) {
        const names = related.get(word) ?? new Set<string>();
        names.add(item.name);
        related.set(word, names);
      }
    }
    relations.set(inventory, related);
  }
  return related;
}

export type Candidates = { topic?: string; entries: Entry[] };

export function recommend(
  batches: Candidates[],
  inventory: Inventory,
  topics: string[],
  used = inventory,
) {
  const related = relatedTo(used);
  const scored = batches
    .flatMap(({ topic, entries }) =>
      entries.flatMap((entry, index) => {
        if (owned(inventory, entry)) return [];
        // Recommend servers RigRune can add. Search still shows the others.
        if (
          !entry.repo &&
          !entry.setup &&
          (!entry.url?.startsWith("https://") || /[?#@{}\s]/.test(entry.url))
        )
          return [];
        const terms = new Set(words(entry.name));
        // Two are enough to name and to count.
        const matches: string[] = [];
        for (const word of terms)
          for (const name of related.get(word) ?? []) {
            if (matches.length === 2) break;
            if (!matches.includes(name)) matches.push(name);
          }
        const score =
          topics.filter((t) => terms.has(t)).length * 2 +
          matches.length +
          (topic === topics[0] ? 1 : 0) +
          Math.log10(1 + (entry.installs ?? 0)) +
          1 / (index + 1);
        const reason = matches.length
          ? "Related to " + matches.join(" and ")
          : topic
            ? "More for " + topic
            : "From " + (entry.sources?.[0] ?? "GitHub");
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
