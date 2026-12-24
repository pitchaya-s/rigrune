import {
  assignmentSkills,
  type Assignment,
  type Snapshot,
  type Target,
} from "../lib/types";
import type { Installed } from "../discover/ProjectReview";
import { type Row, type Station } from "./stations";

/** What a deployment holds against what its collection asks for now. */
export function membership(
  memberships: Snapshot["memberships"],
  group: string,
  active?: Assignment,
  overrides?: string[],
) {
  const members = Object.keys(memberships[group] ?? {});
  const { current, duplicates } = assignmentSkills(active);
  const excluded =
    overrides ??
    active?.excluded ??
    (active ? members.filter((id) => !current.has(id)) : []);
  const omitted = new Set(excluded);
  const desired = new Set(members.filter((id) => !omitted.has(id)));
  const added = [...desired].filter((id) => !current.has(id));
  // A copy of a skill read from another folder goes on the next update.
  const removed = [
    ...[...current].filter((id) => !desired.has(id)),
    ...duplicates.filter((id) => desired.has(id)),
  ];
  return { members, excluded, desired, current, added, removed };
}

type Pending = Pick<Assignment, "updates" | "changed" | "moved"> & {
  added: string[];
  removed: string[];
};
/** What an update would do, such as "1 to add, 2 to update". */
export const pendingText = (pending: Pending) =>
  [
    [pending.added, "to add"],
    [pending.updates, "to update"],
    [pending.moved, "to move"],
    [pending.removed, "to remove"],
    [pending.changed, "edited or deleted"],
  ]
    .filter(([list]) => list?.length)
    .map(([list, text]) => list!.length + " " + text)
    .join(", ");

export const pending = (
  memberships: Snapshot["memberships"],
  active: Assignment,
) =>
  pendingText({
    ...active,
    ...membership(memberships, active.target.group, active),
  });

/** Every deployment on a machine whose collection has moved on. */
export const waiting = (
  { memberships, assignments, missingProjects }: Snapshot,
  enabled: (harness: string) => boolean,
) =>
  assignments.filter(
    (a) =>
      enabled(a.target.harness) &&
      !missingProjects?.includes(a.target.project ?? "") &&
      pending(memberships, a),
  );

export const refresh = (station: Station, active: Assignment): Row => ({
  station,
  target: active.target,
  action: "refresh",
  adopt: false,
  exclude: membership(station.data.memberships, active.target.group, active)
    .excluded,
});

/** What it takes to have a collection in these harnesses of a project. */
export const deployments = (
  station: Station,
  { group, folder, harnesses }: Installed,
): Row[] =>
  harnesses.flatMap((harness) => {
    const target = { group, project: folder, harness };
    const active = station.data.assignments.find(
      ({ target: t }) =>
        t.group === group && t.project === folder && t.harness === harness,
    );
    if (!active) return { station, target, action: "enable", adopt: false };
    return pending(station.data.memberships, active)
      ? refresh(station, active)
      : [];
  });

export const removal = (station: Station, target: Target): Row => ({
  station,
  target,
  action: "disable",
  adopt: false,
});
