import type { Activity } from "../library/activity";
import type { Catalog, Snapshot } from "./types";

export const collectionSorts = [
  { value: "name", label: "Name" },
  { value: "size", label: "Most resources" },
  { value: "used", label: "Last used" },
  { value: "custom", label: "Custom order" },
] as const;
export type CollectionSort = (typeof collectionSorts)[number]["value"];
type Shelf = Pick<Catalog, "groups" | "pinned" | "order">;

/** The last part of a path: "Work/Rust" is "Rust". */
export const leafOf = (group: string) =>
  group.slice(group.lastIndexOf("/") + 1);
export const folderOf = (group: string) =>
  group.slice(0, Math.max(0, group.lastIndexOf("/")));
/** Nearest first: "A/B/C" gives "A/B", then "A". */
export function foldersOf(group: string) {
  const list: string[] = [];
  for (let at = folderOf(group); at; at = folderOf(at)) list.push(at);
  return list;
}
/** Folders are the collections with others inside. */
export function folders(groups: string[]) {
  const parents = new Set(groups.map(folderOf));
  return groups.filter((g) => parents.has(g));
}
/** Folders that open and close. A pinned collection shows outside its own. */
export const openable = ({ groups, pinned = [] }: Shelf) =>
  new Set(groups.filter((g) => !pinned.includes(g)).map(folderOf));
/** The pinned collection that this one shows with, which can be itself. */
export const pinOf = ({ pinned = [] }: Shelf, group: string) =>
  [group, ...foldersOf(group)].find((g) => pinned.includes(g));
/** How far in it shows. A pinned one starts at the edge, whatever its folder. */
export function depthOf(shelf: Shelf, group: string) {
  const pin = pinOf(shelf, group);
  return foldersOf(group).length - (pin ? foldersOf(pin).length : 0);
}
/** Whether every folder that it shows in is open. */
export function inOpenFolder(shelf: Shelf, group: string, closed: string[]) {
  const pin = pinOf(shelf, group);
  if (pin === group) return true;
  const outside = pin ? foldersOf(pin) : [];
  return !foldersOf(group).some(
    (f) => closed.includes(f) && !outside.includes(f),
  );
}
/** Collections that show side by side, in one folder. */
export function siblings(shelf: Shelf, group: string) {
  const pinned = new Set(shelf.pinned);
  return shelf.groups.filter((g) =>
    pinned.has(group)
      ? pinned.has(g)
      : !pinned.has(g) && folderOf(g) === folderOf(group),
  );
}

/** Pinned collections first, and each one followed by what is inside. */
export function sortCollections(
  { catalog, memberships }: { catalog: Shelf } & Pick<Snapshot, "memberships">,
  sort: CollectionSort,
  activity?: Activity,
) {
  const names = new Intl.Collator("en", { numeric: true, sensitivity: "base" });
  const place = new Map(catalog.order?.map((g, i) => [g, i]));
  const value = (g: string) => {
    const ids = Object.keys(memberships[g] ?? {});
    if (sort === "size") return -ids.length;
    if (sort === "custom") return place.get(g) ?? place.size;
    if (sort === "name") return 0;
    const times = ids.map((id) => activity?.items[id]?.last);
    return -Math.max(0, ...times.map((t) => (t ? Date.parse(t) : 0)));
  };
  const values = new Map(catalog.groups.map((g) => [g, value(g)]));
  const sorted = [...catalog.groups].sort(
    (a, b) =>
      values.get(a)! - values.get(b)! || names.compare(leafOf(a), leafOf(b)),
  );
  const pinned = new Set(catalog.pinned);
  const inside = new Map<string, string[]>();
  for (const g of sorted) {
    if (pinned.has(g)) continue;
    const parent = foldersOf(g).find((f) => values.has(f)) ?? "";
    inside.set(parent, [...(inside.get(parent) ?? []), g]);
  }
  const branch = (g: string): string[] => [
    g,
    ...(inside.get(g) ?? []).flatMap(branch),
  ];
  return [
    ...sorted.filter((g) => pinned.has(g)),
    ...(inside.get("") ?? []),
  ].flatMap(branch);
}
