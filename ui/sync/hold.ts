import type { Hold, SyncRow } from "./git";

/** The key of a change to a collection itself. */
const collection = (name: string) => "Collection:" + name;
const isCollection = (row: SyncRow) => row.kind === "Collection";

/** The collections a resource is in before and after. */
function homes(row: SyncRow): [was: string[], will: string[]] {
  const { change, collections = [], joins = [], leaves = [] } = row;
  if (change === "add") return [[], collections];
  if (change === "remove") return [collections, []];
  const stays = collections.filter((name) => !joins.includes(name));
  return [[...stays, ...leaves], collections];
}

/** The changes that go in or out of each collection, and of those inside. */
export function changesIn(rows: SyncRow[]) {
  const found = new Map<string, Set<string>>();
  const put = (name: string, key: string) => {
    for (let end = name.length; end > 0; end = name.lastIndexOf("/", end - 1)) {
      const at = name.slice(0, end);
      if (!found.has(at)) found.set(at, new Set());
      found.get(at)!.add(key);
    }
  };
  for (const row of rows) {
    if (isCollection(row)) put(row.name, row.key);
    else {
      const whole = row.change === "add" || row.change === "remove";
      const names = whole
        ? (row.collections ?? [])
        : [...(row.joins ?? []), ...(row.leaves ?? [])];
      for (const name of names) put(name, row.key);
    }
  }
  return found;
}

/**
 * Adds what can't sync while these changes wait. RigRune does the same when it
 * syncs, in `hold` of `sync/setup.rs`.
 */
function complete(rows: SyncRow[], held: Set<string>) {
  const change = new Map(rows.map((row) => [row.key, row.change]));
  const away = (name: string) =>
    held.has(collection(name)) && change.get(collection(name)) === "add";
  for (const row of rows) {
    if (isCollection(row)) continue;
    const [was, will] = homes(row);
    if (!held.has(row.key) && will.length) {
      const left = will.filter((name) => !away(name));
      // Nothing would list it, or nothing else changes about it.
      const same =
        left.length < will.length &&
        row.change === "organize" &&
        !row.tags &&
        left.length === was.length &&
        left.every((name) => was.includes(name));
      if (!left.length || same) held.add(row.key);
    }
    // A collection that goes away stays for what is in it.
    if (held.has(row.key))
      for (const name of was)
        if (change.get(collection(name)) === "remove")
          held.add(collection(name));
  }
  return held;
}

/** Holds changes back, or lets them go, with what belongs to them. */
export function toggled(
  rows: SyncRow[],
  within: ReturnType<typeof changesIn>,
  held: Set<string>,
  chosen: SyncRow[],
  hold: boolean,
) {
  const next = new Set(held);
  const added = new Set(
    rows.flatMap((r) => (isCollection(r) && r.change === "add" ? [r.key] : [])),
  );
  for (const row of chosen) {
    const keys = isCollection(row) ? within.get(row.name)! : [];
    for (const key of [row.key, ...keys])
      if (hold) next.add(key);
      else next.delete(key);
    // What is in a new collection needs it.
    if (!hold && !isCollection(row))
      for (const key of homes(row)[1].map(collection))
        if (added.has(key)) next.delete(key);
  }
  return complete(rows, next);
}

export const going = (rows: SyncRow[], held: Iterable<string>) => {
  const waits = new Set(held);
  return rows.filter((row) => !waits.has(row.key));
};

export const sameHold = (a: Hold, b: Hold) =>
  (["incoming", "outgoing"] as const).every((side) => {
    const [one, two] = [a, b].map((hold) => new Set(hold[side]));
    return one.size === two.size && [...one].every((key) => two.has(key));
  });
