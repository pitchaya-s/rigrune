import type { Catalog, Labels, Resource, Snapshot } from "../lib/types";
import type { Activity, ActivityItem } from "./activity";

type Inventory = Snapshot["inventory"];
type Joined = {
  inventory: Inventory;
  /** Entries that aren't shown, with the one that stands for their server. */
  hidden: Map<string, string>;
};

const unique = <T>(lists: T[][]) => [...new Set(lists.flat())];

/** All entries of the shared server that this one belongs to. */
export function entriesOf(id: string, shared: Inventory["shared"] = {}) {
  const server = shared[id];
  return server
    ? Object.keys(shared).filter((entry) => shared[entry] === server)
    : [id];
}

/** Most changes leave the inventory as it was. */
const known = new WeakMap<Inventory, Joined>();

function join(inventory: Inventory): Joined {
  const { shared = {}, items } = inventory;
  const before = known.get(inventory);
  if (before) return before;
  const servers = new Map<string, Resource[]>();
  for (const item of items) {
    const server = shared[item.id];
    if (server) servers.set(server, [...(servers.get(server) ?? []), item]);
  }
  const hidden = new Map<string, string>();
  const shown = new Map<string, Resource>();
  for (const [server, entries] of servers) {
    if (entries.length < 2) continue;
    const main = entries.find((r) => r.id === server) ?? entries[0];
    // One that is turned off in its file says nothing about the others.
    const on = entries.filter((r) => r.scope !== "Paused");
    const from = on.length ? on : [main];
    const locations: Record<string, string[]> = {};
    for (const { scope, readers, locations: own } of from)
      for (const [place, names] of Object.entries(own ?? { [scope]: readers }))
        locations[place] = unique([locations[place] ?? [], names]);
    shown.set(main.id, {
      ...main,
      scope: from.includes(main) ? main.scope : from[0].scope,
      readers: unique(from.map((r) => r.readers)),
      locations,
    });
    for (const { id } of entries) if (id !== main.id) hidden.set(id, main.id);
  }
  const joined = {
    hidden,
    inventory: hidden.size
      ? {
          ...inventory,
          items: items.flatMap((r) =>
            hidden.has(r.id) ? [] : [shown.get(r.id) ?? r],
          ),
        }
      : inventory,
  };
  known.set(inventory, joined);
  return joined;
}

function joinLabels(catalog: Catalog, id: string, entries: string[]): Labels {
  const all = entries.flatMap((entry) => catalog.labels[entry] ?? []);
  return {
    ...catalog.labels[id],
    favorite: all.some((l) => l.favorite),
    groups: unique(all.map((l) => l.groups)),
    tags: unique(all.map((l) => l.tags)),
  };
}

/** A shared server is one resource, however many harnesses have an entry for
 * it. Deployments still work with each entry, so this is only for display. */
export function joinServers(source: Snapshot): Snapshot {
  const { hidden, inventory } = join(source.inventory);
  if (!hidden.size) return source;
  const shown = (id: string) => hidden.get(id) ?? id;
  const { catalog } = source;
  const labels = { ...catalog.labels };
  for (const id of new Set(hidden.values()))
    labels[id] = joinLabels(
      catalog,
      id,
      entriesOf(id, source.inventory.shared),
    );
  const recipes = Object.fromEntries(
    Object.entries(catalog.recipes).map(([group, recipe]) => [
      group,
      { ...recipe, omit: unique([recipe.omit.map(shown)]) },
    ]),
  );
  const memberships = { ...source.memberships };
  for (const [group, rows] of Object.entries(memberships)) {
    const found = [...hidden.keys()].filter((id) => rows[id]);
    if (!found.length) continue;
    const next = { ...rows };
    for (const id of found) {
      next[shown(id)] = unique([next[shown(id)] ?? [], next[id]]);
      delete next[id];
    }
    memberships[group] = next;
  }
  return {
    ...source,
    inventory,
    memberships,
    catalog: { ...catalog, labels, recipes },
    assignments: source.assignments.map((a) => ({
      ...a,
      claims: Object.fromEntries(
        Object.entries(a.claims).map(([path, ids]) => [
          path,
          unique([ids.map(shown)]),
        ]),
      ),
    })),
  };
}

/** What every harness recorded about a shared server, under the entry that
 * stands for it. */
export function joinActivity(
  activity: Activity | undefined,
  { inventory }: Pick<Snapshot, "inventory">,
) {
  const { hidden } = join(inventory);
  if (!activity || !hidden.size) return activity;
  const items = { ...activity.items };
  for (const id of new Set(hidden.values())) {
    const all = entriesOf(id, inventory.shared).flatMap(
      (entry) => activity.items[entry] ?? [],
    );
    if (all.length) items[id] = all.reduce(joinUse);
  }
  return { ...activity, items };
}

function joinUse(a: ActivityItem, b: ActivityItem): ActivityItem {
  const uses = { ...a.uses };
  for (const [name, n] of Object.entries(b.uses ?? {}))
    uses[name] = (uses[name] ?? 0) + n;
  const last = [a.last, b.last].filter((time) => time !== undefined);
  const without = unique([
    a.unused ?? a.idle ?? [],
    b.unused ?? b.idle ?? [],
  ]).filter((name) => !uses[name]);
  return {
    uses,
    last: last.sort().at(-1),
    tokens: { ...a.tokens, ...b.tokens },
    [last.length ? "idle" : "unused"]: without.length ? without : undefined,
  };
}

/** Changes the labels of a resource. For a shared server, what is added goes
 * to this entry, and what is taken away leaves all of them. */
export function editLabels(
  catalog: Catalog,
  id: string,
  shared: Inventory["shared"],
  edit: (labels: Labels) => void,
) {
  const entries = entriesOf(id, shared);
  const own = joinLabels(catalog, id, [id]);
  const before = joinLabels(catalog, id, entries);
  const after = structuredClone(before);
  edit(after);
  for (const entry of entries) {
    const labels = catalog.labels[entry];
    if (!labels || entry === id) continue;
    labels.favorite &&= after.favorite;
    labels.groups = labels.groups.filter((g) => after.groups.includes(g));
    labels.tags = labels.tags.filter((t) => after.tags.includes(t));
  }
  // What another entry already has stays with that one.
  const keep = (key: "groups" | "tags") =>
    after[key].filter((v) => own[key].includes(v) || !before[key].includes(v));
  catalog.labels[id] = {
    ...after,
    favorite: after.favorite && (own.favorite || !before.favorite),
    groups: keep("groups"),
    tags: keep("tags"),
  };
}
