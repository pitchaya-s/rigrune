import { useEffect, useState } from "react";
import type { Lacking, Share } from "../discover/choices";
import { call } from "../lib/hosts";
import { shared } from "../lib/shared";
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
  /** RigRune 0.1.0-beta.10 on another machine has a second list. */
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
const known = shared<Record<string, Suggested>>({});

/** The collections that suit a project, or any of them in Home. */
export function useSuggestions(place: Place, skip: boolean) {
  const { key, project, station } = place;
  const { version } = station.data;
  const all = known.useValue();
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
        if (found) known.set({ ...known.get(), [key]: found });
        if (active) setState({ key: key + version });
      })
      .catch((e) => active && setState({ key: key + version, error: "" + e }));
    return () => {
      active = false;
    };
  }, [key, version, skip]);
  const done = state?.key === key + version;
  return {
    found: all[key] as Suggested | undefined,
    reading: !skip && !done,
    error: done ? state.error : undefined,
  };
}

type Tokens = Record<string, Record<string, number>>;
/** The collections that were weighed since a scan. */
const weighed = new WeakMap<Station["data"], Set<string>>();
// Tokens of a resource rarely change, so the last ones do until then.
const weights = shared<Tokens>({});

/** About how many tokens the resources of some collections take in a session,
 * by resource and harness. */
export function useWeights({ machine, data }: Station, groups: string[]) {
  useEffect(() => {
    const done = weighed.get(data) ?? new Set();
    weighed.set(data, done);
    const wanted = groups.filter((group) => !done.has(group));
    if (!wanted.length) return;
    // What a search finds changes with every letter.
    const wait = setTimeout(() => {
      wanted.forEach((group) => done.add(group));
      call<{ tokens: Tokens }>(machine, { action: "weigh", groups: wanted })
        .then(({ tokens }) => weights.set({ ...weights.get(), ...tokens }))
        // Another machine may have an older RigRune. The page works without.
        .catch(() => {});
    }, 200);
    return () => clearTimeout(wait);
  }, [groups.join("\n"), data]);
  return weights.useValue();
}
