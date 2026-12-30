import { getLabels, type Labels, type Resource } from "../lib/types";
import type { Assignment, Snapshot } from "../lib/types";
import { remember } from "../lib/remember";
import { duplicates, matches, similarNames } from "./organization";
import { all } from "../app/navigation";
import type { Activity } from "./activity";

type Memberships = Snapshot["memberships"];

/** The collections of each resource, without folders that only pass it on. */
const collectionsOf = remember((memberships: Memberships) => {
  const found = new Map<string, string[]>();
  for (const [g, rows] of Object.entries(memberships)) {
    const passed = "Included · " + g + "/";
    for (const [id, reasons] of Object.entries(rows)) {
      if (reasons.every((reason) => reason.startsWith(passed))) continue;
      const groups = found.get(id);
      if (groups) groups.push(g);
      else found.set(id, [g]);
    }
  }
  return found;
});

/** How many resources each collection shows. */
const sizesOf = remember((memberships: Memberships, items: Resource[]) => {
  const ids = new Set(items.map((r) => r.id));
  return new Map(
    Object.entries(memberships).map(([g, rows]) => {
      let size = 0;
      for (const id in rows) if (ids.has(id)) size++;
      return [g, size];
    }),
  );
});

const deploymentsOf = remember((assignments: Assignment[]) => {
  const found = new Map<string, Assignment[]>();
  for (const assignment of assignments)
    for (const id of Object.values(assignment.claims).flat()) {
      const list = found.get(id);
      if (list) list.push(assignment);
      else found.set(id, [assignment]);
    }
  return found;
});

// Most changes leave the resources as they were.
const copiesOf = remember(duplicates);
const similarOf = remember(similarNames);
const nowhere: Assignment[] = [];

export function libraryIndex(
  {
    catalog: c,
    memberships,
    inventory: { items },
    assignments,
    home,
    variants,
    copies: groups,
  }: Snapshot,
  activity?: Activity,
) {
  const collections = collectionsOf(memberships);
  const deployments = deploymentsOf(assignments);
  const copies = copiesOf(items, groups);
  const similar = similarOf(items, variants);
  const known = new Map<string, Labels>();
  const labels = (id: string) => {
    let found = known.get(id);
    if (!found) {
      found = { ...getLabels(c, id), groups: collections.get(id) ?? [] };
      known.set(id, found);
    }
    return found;
  };
  const active = (id: string) => deployments.get(id) ?? nowhere;

  function belongs(view: string): (r: Resource) => boolean {
    if (view.startsWith("saved:")) {
      const saved = c.filters[view.slice(6)];
      return (r) => !!saved && matches(r, getLabels(c, r.id), saved, home);
    }
    if (view.startsWith("group:")) {
      const rows = memberships[view.slice(6)];
      return (r) => !!rows?.[r.id];
    }
    switch (view) {
      case all:
        return () => true;
      case "Inbox":
        return (r) => !collections.has(r.id);
      case "Favorites":
        return (r) => !!c.labels[r.id]?.favorite;
      case "Deployed":
        return (r) => deployments.has(r.id);
      case "MCP servers":
        return (r) => r.kind === "MCP";
      case "Unused":
        return (r) => !!activity?.items[r.id]?.unused;
      case "Duplicates":
        return (r) => copies.has(r.id);
      case "Similar names":
        return (r) => similar.has(r.id);
    }
    return () => false;
  }
  const views = new Map<string, Resource[]>();
  /** What a view of the library shows, before anything filters it. */
  const inView = (view: string) => {
    let found = views.get(view);
    if (!found) {
      found = view === all ? items : items.filter(belongs(view));
      views.set(view, found);
    }
    return found;
  };
  return {
    active,
    labels,
    copies,
    similar,
    inView,
    sizes: sizesOf(memberships, items),
  };
}
