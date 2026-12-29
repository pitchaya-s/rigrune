import { foldersOf } from "../lib/collections";
import type { Machine } from "../lib/hosts";
import {
  assignmentSkills,
  type Assignment,
  type Resource,
  type Target,
} from "../lib/types";
import { missing, type Place } from "./DeploymentLocations";
import { rowKey, type Row, type Station } from "./stations";
import { pending as pendingFor } from "./updates";

export const marks = {
  Enabled: "On",
  Changed: "Update available",
  Off: "Off",
  Partial: "Off, but its skills are already provided",
  Provided: "Provided by Home, a parent or another harness",
  There: "Already there",
  Staged: "Staged",
};
export type Mark = keyof typeof marks;

// Resources by ID, built once per scan.
const itemCache = new WeakMap<Station["data"], Map<string, Resource>>();
export function itemsOf(data: Station["data"]) {
  let items = itemCache.get(data);
  if (!items) {
    items = new Map(data.inventory.items.map((r) => [r.id, r]));
    itemCache.set(data, items);
  }
  return items;
}

type Members = { ids: string[]; some: boolean; every: boolean };

/** What a collection is like for each harness in each place, with the staged
 * changes counted in. */
export function readLooks(stations: Station[], draft: Record<string, Row>) {
  const index = new Map<string, Assignment>();
  for (const s of stations)
    for (const a of s.data.assignments)
      index.set(rowKey(s.machine, a.target), a);
  const on = (m: Machine, target: Target) => {
    const key = rowKey(m, target);
    const staged = draft[key]?.action;
    return staged === "enable" || (index.has(key) && staged !== "disable");
  };
  const members = new Map<string, Members>();
  function membersOf(data: Station["data"], group: string) {
    const key = stations.findIndex((s) => s.data === data) + "\n" + group;
    let found = members.get(key);
    if (!found) {
      const items = itemsOf(data);
      const ids = Object.keys(data.memberships[group] ?? {});
      const skills = ids.filter((id) => items.get(id)?.kind === "Skill");
      found = {
        ids,
        some: skills.length > 0,
        every: skills.length === ids.length,
      };
      members.set(key, found);
    }
    return found;
  }
  // What deployments put where a harness reads it.
  const placed = new Map<string, Set<string>>();
  function placedFor(data: Station["data"], harness: string) {
    const key = stations.findIndex((s) => s.data === data) + "\n" + harness;
    let found = placed.get(key);
    if (!found) {
      const { home = [], project = [] } = data.skillSources?.[harness] ?? {};
      const folders = [harness, ...home, ...project];
      found = new Set(
        data.assignments
          .filter((a) => folders.includes(a.target.harness))
          .flatMap((a) => [...assignmentSkills(a).current]),
      );
      placed.set(key, found);
    }
    return found;
  }
  // A harness reads Home in every project, and a collection includes its
  // nested collections, so either can already provide a cell.
  // Where the cell's collection already reaches this harness. `partial`
  // means only its skills do, so the cell can still be turned on for the rest.
  function coveredBy(
    p: Place,
    group: string,
    harness: string,
  ): { via: string[]; harnesses?: boolean; partial?: boolean } {
    const m = p.station.machine;
    const parent = foldersOf(group).find((g) =>
      on(m, { group: g, project: p.project, harness }),
    );
    if (parent) return { via: [parent.split("/").at(-1)!] };
    const lineage = [group, ...foldersOf(group)];
    if (
      p.project !== null &&
      lineage.some((g) => on(m, { group: g, project: null, harness }))
    )
      return { via: ["Home"] };
    // Another harness's skill folder that this one reads, such as Claude
    // Code's .claude/skills, covers only skills. Account for isolation
    // before a staged deployment writes Grok's import settings.
    const { data } = p.station;
    if (
      data.compat?.some(
        (s) =>
          s.harness === harness &&
          s.on &&
          (harness === "Grok" || !s.folders.length),
      )
    )
      return { via: [] };
    const skills = membersOf(data, group);
    if (!skills.some) return { via: [] };
    const partial = !skills.every;
    const sources = data.skillSources?.[harness];
    const at = (project: string | null, names: string[] = []) =>
      names.filter((name) =>
        lineage.some((g) => on(m, { group: g, project, harness: name })),
      );
    const via = [
      ...new Set([
        ...(p.project !== null ? at(p.project, sources?.project) : []),
        ...at(null, sources?.home),
      ]),
    ];
    return { via, harnesses: true, partial };
  }

  // The harness already reads every resource from where it is, such as skills
  // in its own folder, so a deployment would have nothing to install.
  function inPlace({ station: { data }, project }: Place, target: Target) {
    const { ids } = membersOf(data, target.group);
    const items = itemsOf(data);
    const skips = data.compat?.some(
      (s) => s.harness === target.harness && s.on,
    );
    // Readers a deployment adds don't count. Removing it takes them away.
    const deployed = placedFor(data, target.harness);
    return (
      ids.length > 0 &&
      ids.every((id) => {
        const item = items.get(id);
        const readers = [
          ...(item?.locations?.Home ?? []),
          ...(project ? (item?.locations?.[project] ?? []) : []),
        ];
        return (
          readers.includes(target.harness) &&
          !deployed.has(id) &&
          (!skips ||
            readers[0] === target.harness ||
            // Isolation leaves the shared folder alone.
            item!.path.includes("/.agents/skills/"))
        );
      })
    );
  }

  function look(p: Place, group: string, harness: string) {
    const { machine, data } = p.station;
    const target = { group, project: p.project, harness };
    const key = rowKey(machine, target);
    const active = index.get(key);
    const gone = missing(p);
    const pending = active && !gone && pendingFor(data.memberships, active);
    const staged = draft[key]?.action;
    const covered =
      !active && !staged ? coveredBy(p, group, harness) : { via: [] };
    const via = covered.via.join(" and ");
    const there =
      !active && !staged && (!via || covered.partial) && inPlace(p, target);
    const mark: Mark = staged
      ? "Staged"
      : pending
        ? "Changed"
        : active
          ? "Enabled"
          : via && !covered.partial
            ? "Provided"
            : there
              ? "There"
              : via
                ? "Partial"
                : "Off";
    return {
      target,
      key,
      active,
      gone,
      pending,
      staged,
      /** What a staged deployment leaves out. */
      exclude: draft[key]?.exclude,
      covered,
      via,
      mark,
    };
  }
  return { index, look };
}
export type Looks = ReturnType<typeof readLooks>;
export type Look = ReturnType<Looks["look"]>;
