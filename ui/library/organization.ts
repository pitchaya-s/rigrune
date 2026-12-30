import type { Catalog, Labels, Resource } from "../lib/types";
import topicWords from "../../src/catalog/topics.json" with { type: "json" };
import { kindLabels, kindOrder } from "../lib/kinds.ts";
import { short } from "../app/navigation.ts";
import { remember } from "../lib/remember.ts";

const rules: [string, RegExp][] = Object.entries(topicWords).map(
  ([topic, words]) => [
    topic,
    new RegExp("\\b(" + words.join("|") + ")\\b", "i"),
  ],
);
function topics(r: Resource, tags: string[]) {
  // Only skill descriptions come from the source. Other descriptions describe
  // how to inspect a file and would match unrelated rules such as "server".
  const fields = [r.name, ...tags.map((tag) => "#" + tag)];
  if (r.kind === "Skill") fields.push(r.description);
  const texts = fields.map((field) => field.replace(/[-_.]/g, " "));
  return rules.flatMap(([topic, rule]) => {
    for (const text of texts) {
      const term = text.match(rule)?.[0];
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
  /** "All", or resource kinds separated by commas. */
  kind: string;
  /** Readers separated by commas. Empty means any reader. */
  reader: string;
  /** Scopes separated by line breaks, since paths may contain commas. */
  location?: string;
};
// Multi-select menus: "" clears the choice, any other value toggles.
export const toggleChoice = (list: string[], value: string) =>
  !value
    ? []
    : list.includes(value)
      ? list.filter((v) => v !== value)
      : [...list, value];
export const readerField = (readers: string[]) => readers.join(",");
export const readerList = (field?: string) => (field ? field.split(",") : []);
export const locationField = (scopes: string[]) => scopes.join("\n");
export const locationList = (field?: string) =>
  field ? field.split("\n") : [];
// Saved filters keep their types in one text field.
export const kindField = (kinds: string[]) => kinds.join(",") || "All";
export const kindList = (field: string) =>
  !field || field === "All" ? [] : field.split(",");
export { kindLabels };
/** Type filter options: every kind present, plus any still selected. */
export function kindOptions(items: Resource[], selected: string[]) {
  const present = new Set([...items.map((i) => i.kind), ...selected]);
  const rank = (k: string) =>
    kindOrder.includes(k) ? kindOrder.indexOf(k) : kindOrder.length;
  return [...present]
    .sort((a, b) => rank(a) - rank(b) || a.localeCompare(b))
    .map((value) => ({ value, label: kindLabels[value] ?? value }));
}
// Readers of a resource in any of the given scopes, or everywhere.
export function readersAt(item: Resource, scopes: string[] = []) {
  const names = scopes.length
    ? [
        ...new Set(
          scopes.flatMap(
            (scope) =>
              item.locations?.[scope] ??
              (item.scope === scope ? item.readers : []),
          ),
        ),
      ]
    : item.readers;
  // Storage labels keep unassigned resources discoverable. Once a harness
  // reads the resource, list only harnesses in the Readers column and filter.
  const harnesses = names.filter(
    (name) => name !== "Library" && name !== "Local folder",
  );
  return harnesses.length ? harnesses : names;
}
/** What a search reads of a resource itself, which takes a while to put
 * together for a large library. */
const texts = new WeakMap<Resource, { home: string; text: string }>();
export function textOf(item: Resource, home: string) {
  let known = texts.get(item);
  if (known?.home !== home) {
    const shown = (path: string) => short(path, home);
    const text = [
      item.name,
      shown(item.path),
      item.description,
      shown(item.scope),
      ...Object.keys(item.locations ?? {}).map(shown),
      ...(item.links ?? []).map(shown),
    ];
    known = { home, text: text.join("\n").toLowerCase() };
    texts.set(item, known);
  }
  return known.text;
}

/** The words of a search, each as it's written in a text to search. */
const wordsOf = remember((query: string, home: string) =>
  query
    .trim()
    .split(/\s+/)
    .map((word) => short(word, home).toLowerCase()),
);

/** Paths are searched as they're shown, with ~ for home. Otherwise a word from
 *  the home directory's own path, such as the user's name, matches everything.
 *  Rust applies the same rule to filters in src/catalog/composition.rs. */
export function matches(
  item: Resource,
  labels: Labels,
  filter: Filter,
  home: string,
) {
  const kinds = kindList(filter.kind);
  if (kinds.length && !kinds.includes(item.kind)) return false;
  const readers = readersAt(item, locationList(filter.location));
  const wanted = readerList(filter.reader);
  if (
    !readers.length ||
    (wanted.length && !wanted.some((r) => readers.includes(r)))
  )
    return false;
  if (!filter.query.trim()) return true;
  const includes = (text: string, word: string) =>
    text.toLowerCase().includes(word);
  return wordsOf(filter.query, home).every((word) =>
    word.startsWith("#")
      ? labels.tags.some((tag) => tag.toLowerCase() === word.slice(1))
      : textOf(item, home).includes(word) ||
        [readers, labels.tags, labels.groups].some((names) =>
          names.some((name) => includes(name, word)),
        ),
  );
}
/** The other members of each group with more than one. */
function others(groups: Iterable<Resource[]>) {
  const result = new Map<string, Resource[]>();
  for (const rows of groups)
    if (rows.length > 1)
      for (const r of rows)
        result.set(
          r.id,
          rows.filter((other) => other !== r),
        );
  return result;
}

/** Resources with the same contents, whatever they are called. */
export function duplicates(items: Resource[], copies: string[][] = []) {
  if (!copies.length) return new Map<string, Resource[]>();
  const known = new Map(items.map((r) => [r.id, r]));
  return others(copies.map((ids) => ids.flatMap((id) => known.get(id) ?? [])));
}

/** Resources that share a name but not their contents. */
export function similarNames(
  items: Resource[],
  variants: Record<string, string> = {},
) {
  const named = new Map<string, Resource[]>();
  for (const r of items) {
    if (!["Skill", "MCP", "Agent", "Rule", "Command", "Hook"].includes(r.kind))
      continue;
    const key = r.kind + ":" + r.name.toLowerCase().replace(/[-_. ]/g, "");
    const rows = named.get(key) ?? [];
    rows.push(r);
    named.set(key, rows);
  }
  const result = others(named.values());
  for (const [id, rows] of result) {
    const own = variants[id];
    const rest = own ? rows.filter((r) => variants[r.id] !== own) : rows;
    if (rest.length) result.set(id, rest);
    else result.delete(id);
  }
  return result;
}

export type Proposal = {
  title: string;
  group: string;
  rows: { item: Resource; reason: string }[];
  included: Set<string>;
};

// Suggestions are a draft. Only explicitly reviewed memberships enter the catalog.
export function propose(
  items: Resource[],
  catalog: Catalog,
  home: string,
): Proposal[] {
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
      if (matches(item, meta, filter, home))
        add(
          "Filter “" + key + "”",
          key,
          item,
          [
            kindList(filter.kind).join(", "),
            readerList(filter.reader).join(", "),
            locationList(filter.location).join(", "),
            filter.query,
          ]
            .filter(Boolean)
            .join(", "),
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
