import { getLabels, type Snapshot, type Resource } from "../lib/types";
import { duplicates, matches, similarNames } from "./organization";
import { all } from "../app/navigation";
import type { Activity } from "./activity";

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
  const effective = new Map<string, string[]>();
  for (const [g, rows] of Object.entries(memberships)) {
    for (const [id, reasons] of Object.entries(rows)) {
      if (reasons.every((reason) => reason.startsWith("Included · " + g + "/")))
        continue;
      const groups = effective.get(id) ?? [];
      groups.push(g);
      effective.set(id, groups);
    }
  }
  const labels = (id: string) => ({
    ...getLabels(c, id),
    groups: effective.get(id) ?? [],
  });

  const copies = duplicates(items, groups);
  const similar = similarNames(items, variants);
  const indexed = new Map<string, typeof assignments>();
  for (const assignment of assignments)
    for (const id of Object.values(assignment.claims).flat()) {
      const list = indexed.get(id) ?? [];
      list.push(assignment);
      indexed.set(id, list);
    }
  const active = (id: string) => indexed.get(id) ?? [];
  const inView = (r: Resource, v: string) => {
    const m = labels(r.id);
    if (v === "Duplicates") return copies.has(r.id);
    if (v === "Similar names") return similar.has(r.id);
    if (v === "Unused") return !!activity?.items[r.id]?.unused;
    if (v.startsWith("saved:")) {
      const saved = c.filters[v.slice(6)];
      return !!saved && matches(r, getLabels(c, r.id), saved, home);
    }
    if (v.startsWith("group:")) return !!memberships[v.slice(6)]?.[r.id];
    return (
      v === all ||
      (v === "Inbox" && !m.groups.length) ||
      (v === "Favorites" && m.favorite) ||
      (v === "Deployed" && active(r.id).length > 0)
    );
  };
  return { active, labels, copies, similar, inView };
}
