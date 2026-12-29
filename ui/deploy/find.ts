import { leafOf } from "../lib/collections.ts";
import type { Resource, Snapshot } from "../lib/types";

export type Hit = {
  group: string;
  /** The resources that fit, when the name of the collection doesn't. */
  ids?: string[];
  /** Only their descriptions do. */
  described?: boolean;
};

/** Collections that fit some words, the closest first: by their own name, by
 * their folder, and then by what is in them. */
export function findCollections(
  groups: string[],
  memberships: Snapshot["memberships"],
  items: Map<string, Resource>,
  query: string,
): Hit[] {
  const words = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return [];
  const has = (text: string) => words.every((word) => text.includes(word));
  const whole = words.join(" ");
  const rank = (group: string) => {
    const path = group.toLowerCase();
    const name = leafOf(path);
    if (name === whole) return 0;
    if (name.startsWith(whole)) return 1;
    if (has(name)) return 2;
    return has(path) ? 3 : 9;
  };
  // Many collections share a resource's words. Each resource is read once.
  const texts = new Map<string, number>();
  const read = (id: string) => {
    let fit = texts.get(id);
    if (fit === undefined) {
      const item = items.get(id);
      const name = item?.name.toLowerCase() ?? "";
      const said = item?.kind === "Skill" ? item.description : "";
      fit = has(name)
        ? 4
        : has(name + " " + (said ?? "").toLowerCase())
          ? 5
          : 9;
      texts.set(id, fit);
    }
    return fit;
  };
  const found = groups.flatMap((group): (Hit & { rank: number })[] => {
    const own = rank(group);
    if (own < 9) return [{ group, rank: own }];
    // What came with a nested collection counts there.
    const ids = Object.entries(memberships[group] ?? {})
      .filter(([, why]) => !why.every((w) => w.startsWith("Included")))
      .map(([id]) => id);
    const best = Math.min(9, ...ids.map(read));
    const fits = ids.filter((id) => read(id) === best);
    return best < 9
      ? [{ group, ids: fits, rank: best, described: best === 5 }]
      : [];
  });
  return found.sort(
    (a, b) => a.rank - b.rank || (b.ids?.length ?? 0) - (a.ids?.length ?? 0),
  );
}
