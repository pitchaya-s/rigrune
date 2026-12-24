import type { Resource, Snapshot } from "../lib/types";
import type { Activity, ActivityItem } from "./activity";

/** The collection that deploys what is kept. */
export const KEPT = "Kept skills";

export type Cleanable = {
  item: Resource;
  use: ActivityItem;
  /** Harnesses that used it, or that a collection deploys it to. */
  wanted: string[];
};

export const cleanup = (version: number, keep: Record<string, string[]>) => ({
  action: "cleanup" as const,
  version,
  keep,
  group: KEPT,
});

/** Whether a harness still reads a skill that these harnesses keep. */
export function reaches(snapshot: Snapshot, harness: string, keep: string[]) {
  const sources = snapshot.skillSources?.[harness]?.home ?? [];
  return keep.includes(harness) || sources.some((by) => keep.includes(by));
}

/** Skills that a harness loads from Home in every session without using
 * them, and that another place would keep away from it. */
export function cleanable(snapshot: Snapshot, activity: Activity) {
  const own = (harness: string, item: Resource) => {
    const folder = snapshot.harnesses.find((h) => h.name === harness)?.user;
    return !!folder && item.path.startsWith(`${snapshot.home}/${folder}/`);
  };
  return snapshot.inventory.items.flatMap((item): Cleanable[] => {
    const use = activity.items[item.id];
    if (item.kind !== "Skill" || item.scope !== "Home" || !use) return [];
    const deployed = snapshot.assignments.filter(
      (a) =>
        a.target.project === null &&
        (a.provided?.[item.id] ||
          Object.values(a.claims).some((ids) => ids.includes(item.id))),
    );
    const wanted = [
      ...new Set([
        ...Object.keys(use.uses ?? {}),
        ...deployed.map((a) => a.target.harness),
      ]),
    ];
    // It would stay where it is.
    if (wanted.some((harness) => own(harness, item))) return [];
    const idle = [...(use.unused ?? []), ...(use.idle ?? [])];
    return idle.some((harness) => !reaches(snapshot, harness, wanted))
      ? [{ item, use, wanted }]
      : [];
  });
}
