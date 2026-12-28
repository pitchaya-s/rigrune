import type { Target } from "../lib/types";
import type { Choice, Station } from "./stations";

/** Something in the library that is about a technology of a project. */
export type Offered = {
  id: string;
  kind: string;
  name: string;
  description: string;
  /** The repository it came from. */
  from: string | null;
  installs: number | null;
  /** What its listing takes in a session of each harness. */
  tokens: Record<string, number>;
  /** Harnesses that read one with this name there already. */
  have: string[];
};
export type Technology = {
  name: string;
  term: string;
  /** What says that the project uses it, and in which file. */
  what: string;
  file: string;
  pick: string | null;
  /** Someone decided about this one before. */
  seen: boolean;
  items: Offered[];
};
type Member = Pick<Offered, "id" | "kind" | "name" | "description"> & {
  tokens: Record<string, number> | null;
  /** In the collection itself, and not through another one. */
  own: boolean;
  /** The technology it was for, which the project no longer uses. */
  gone: string | null;
};
export type Suggestion = {
  folder: string;
  group: string;
  exists: boolean;
  known: boolean;
  reviewed: boolean;
  harnesses: string[];
  technologies: Technology[];
  members: Member[];
};
export type Report = {
  version: number;
  projects: Suggestion[];
  /** Technologies that skills.sh can still say something about. */
  waiting: number;
};

/** What a project gets, and where. */
export type Plan = { ticked: string[]; harnesses: string[] };

export const nameOfFolder = (folder: string) =>
  folder.slice(folder.lastIndexOf("/") + 1);

/** What to begin with: what it has, and what is suggested. */
export function begin({ members, technologies, harnesses }: Suggestion): Plan {
  const ids = [
    ...members.filter((m) => !m.gone).map((m) => m.id),
    ...technologies.flatMap((t) => t.pick ?? []),
  ];
  return { ticked: [...new Set(ids)], harnesses };
}

export function changes(project: Suggestion, { ticked }: Plan) {
  const members = new Set(project.members.map((m) => m.id));
  const add: Record<string, string> = {};
  for (const { term, items } of project.technologies)
    for (const { id } of items)
      if (ticked.includes(id) && !members.has(id)) add[id] ??= term;
  const remove = project.members.filter((m) => m.own && !ticked.includes(m.id));
  return { add, remove: remove.map((m) => m.id) };
}

/** The deployments that give the project what was picked. */
export function deployments(
  { data }: Station,
  project: Suggestion,
  plan: Plan,
): Choice[] {
  const { folder, group } = project;
  const { add, remove } = changes(project, plan);
  const changed = Object.keys(add).length + remove.length > 0;
  const there = data.assignments.filter(
    ({ target }) => target.group === group && target.project === folder,
  );
  const target = (harness: string): Target => ({
    group,
    harness,
    project: folder,
  });
  const wanted = plan.ticked.length ? plan.harnesses : [];
  const rows: Choice[] = there
    .filter((a) => !wanted.includes(a.target.harness))
    .map((a) => ({ target: a.target, action: "disable", adopt: false }));
  for (const harness of wanted) {
    const now = there.find((a) => a.target.harness === harness);
    if (!now)
      rows.push({ target: target(harness), action: "enable", adopt: false });
    else if (changed)
      rows.push({
        target: now.target,
        action: "refresh",
        adopt: false,
        // Something left out before can be picked now.
        exclude: now.excluded?.filter((id) => !(id in add)),
      });
  }
  return rows;
}

/** The part of the request that arranges a project's collection. */
export function arranged(project: Suggestion, plan: Plan) {
  return {
    folder: project.folder,
    group: project.group,
    ...changes(project, plan),
    seen: project.technologies.filter((t) => t.items.length).map((t) => t.term),
  };
}
export type Arranged = ReturnType<typeof arranged>;

/** Estimated tokens that all of it takes in a session, by harness. */
export function weight(project: Suggestion, { ticked, harnesses }: Plan) {
  const all = new Map<string, Record<string, number>>();
  for (const { items } of project.technologies)
    for (const { id, tokens } of items) all.set(id, tokens);
  for (const { id, tokens } of project.members) all.set(id, tokens ?? {});
  return harnesses.map((harness) => ({
    harness,
    tokens: ticked.reduce((n, id) => n + (all.get(id)?.[harness] ?? 0), 0),
  }));
}
