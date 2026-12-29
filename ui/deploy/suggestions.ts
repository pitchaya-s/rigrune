import { useEffect, useState } from "react";
import type { Lacking, Share } from "../discover/choices";
import { call } from "../lib/hosts";
import type { Place } from "./DeploymentLocations";
import type { Station } from "./stations";

/** Why something suits a project: what says so, and in which file. */
export type Reason = { name: string; what: string; file: string };
/** A resource that public projects choose. */
export type Pick = Share & { id: string };
export type Suggestion = {
  group: string;
  reasons: Reason[];
  /** The resources that fit, when that isn't everything. */
  only: string[] | null;
  /** The most chosen first. An older RigRune doesn't say. */
  picks?: Pick[];
};
export type Suggested = Lacking & {
  /** Harnesses that people use in the project. */
  harnesses: string[];
  /** Home has none. */
  technologies?: string[];
  collections: Suggestion[];
  /** Others about what the project uses. */
  more?: Suggestion[];
  /** Technologies that nothing in the library is about. */
  missing: Reason[];
};

export function evidence({ name, what, file }: Reason) {
  if (what && file) return `${what} in ${file}`;
  if (what) return `${name} is ${what}`;
  return file || name;
}

// What a place got before shows until the new answer is there.
const known = new Map<string, Suggested>();

/** The collections that suit a project, or any of them in Home. */
export function useSuggestions(place: Place, skip: boolean) {
  const { key, project, station } = place;
  const { version } = station.data;
  const [state, setState] = useState<{ key: string; error?: string }>();
  useEffect(() => {
    if (skip) return;
    let active = true;
    call<{ projects: Suggested[]; everywhere?: Suggested }>(station.machine, {
      action: "suggest",
      folders: project ? [project] : [],
    })
      .then(({ projects, everywhere }) => {
        const found = project ? projects[0] : everywhere;
        if (found) known.set(key, found);
        if (active) setState({ key: key + version });
      })
      .catch((e) => active && setState({ key: key + version, error: "" + e }));
    return () => {
      active = false;
    };
  }, [key, version, skip]);
  const done = state?.key === key + version;
  return {
    found: known.get(key),
    reading: !skip && !done,
    error: done ? state.error : undefined,
  };
}

type Tokens = Record<string, Record<string, number>>;
const weighed = new WeakMap<
  Station["data"],
  { groups: Set<string>; tokens: Tokens }
>();
// Tokens of a resource rarely change, so the last ones do until then.
let before: Tokens = {};

/** About how many tokens the resources of some collections take in a session,
 * by resource and harness. */
export function useWeights({ machine, data }: Station, groups: string[]) {
  const [, redraw] = useState(0);
  const all = weighed.get(data) ?? { groups: new Set(), tokens: before };
  weighed.set(data, all);
  const wanted = groups.filter((group) => !all.groups.has(group));
  useEffect(() => {
    if (!wanted.length) return;
    // What a search finds changes with every letter.
    const wait = setTimeout(() => {
      wanted.forEach((group) => all.groups.add(group));
      call<{ tokens: Tokens }>(machine, { action: "weigh", groups: wanted })
        .then(({ tokens }) => {
          all.tokens = before = { ...all.tokens, ...tokens };
          redraw((n) => n + 1);
        })
        // Another machine may have an older RigRune. The page works without.
        .catch(() => {});
    }, 200);
    return () => clearTimeout(wait);
  }, [wanted.join("\n"), data]);
  return all.tokens;
}
