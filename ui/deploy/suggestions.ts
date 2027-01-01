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
/** A resource that suits a project by itself. */
export type Best = Partial<Share> & {
  id: string;
  /** The collection to deploy it from. */
  group: string;
  reason: Reason | null;
  /** Another project that has it. */
  also?: string;
};
type Extra = { id: string; group: string };
/** Who to ask for more, and how. */
export type Question = {
  harness: string;
  /** Nothing leaves it to the harness. */
  model: string;
  /** The same for how much it thinks. Missing if nobody can choose. */
  effort?: string;
  /** Whether it looks through the project first. */
  read?: boolean;
  /** What to look for, if that isn't what RigRune would ask. */
  prompt?: string;
};
/** What a harness would add to that. */
type Asked = {
  /** The last one that someone asked. */
  harness: string;
  /** Until there is an answer. */
  batch?: string;
  /** It looks through the project too. */
  read?: boolean;
  problem?: string;
  /** The last answer, who gave it, and to what. */
  answer?: { harness: string; prompt?: string; picks: Extra[] };
};
export type Suggested = Lacking & {
  /** Harnesses that people use in the project. */
  harnesses: string[];
  /** Home has none. */
  technologies?: string[];
  /** The best ones first. An older RigRune only has collections. */
  best?: Best[];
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

/** How much to suggest. */
export const levels = [
  {
    value: "few",
    label: "Few",
    about:
      "Guides to what this project is built on, and what many projects like it use",
  },
  { value: "normal", label: "Normal", about: "What suits this project" },
  {
    value: "many",
    label: "Many",
    about:
      "Also what is about a small part of this project, or what fewer projects like it use",
  },
] as const;
export type Level = (typeof levels)[number]["value"];

type Answer = Suggested & {
  /** An older RigRune has none of these two. */
  level?: Level;
  /** The harnesses that can look for more. */
  installed?: string[];
};
// What a place got before shows until the new answer is there.
const known = shared<Record<string, Answer>>({});

/** The collections that suit a project, or any of them in Home. */
export function useSuggestions(place: Place, level: Level, skip: boolean) {
  const { project, station } = place;
  const key = level + " " + place.key;
  const { version } = station.data;
  const all = known.useValue();
  const [state, setState] = useState<{ key: string; error?: string }>();
  useEffect(() => {
    if (skip) return;
    let active = true;
    call<{
      projects: Suggested[];
      everywhere?: Suggested;
      level?: Level;
      installed?: string[];
    }>(station.machine, {
      action: "suggest",
      folders: project ? [project] : [],
      level,
    })
      .then(({ projects, everywhere, level, installed }) => {
        const one = project ? projects[0] : everywhere;
        const found = one && { ...one, level, installed };
        if (found) known.set({ ...known.get(), [key]: found });
        if (active) setState({ key: key + version });
      })
      .catch((e) => active && setState({ key: key + version, error: "" + e }));
    return () => {
      active = false;
    };
  }, [key, version, skip]);
  const done = state?.key === key + version;
  const others = levels.map(({ value }) => all[value + " " + place.key]);
  return {
    found: (all[key] ?? others.find(Boolean)) as Answer | undefined,
    reading: !skip && !done,
    error: done ? state.error : undefined,
  };
}

// An answer uses quota, so it stays when someone looks at another place.
const asked = shared<Record<string, Asked>>({});
/** The questions without an answer yet, by what stops them. */
const open = new Set<string>();

/** Asks a harness what else suits a project. */
export function useAsk({ key, project, station: { machine } }: Place) {
  const all = asked.useValue();
  const put = (value: Asked) => asked.set({ ...asked.get(), [key]: value });
  async function ask(question: Question, level: Level) {
    const { harness, prompt, read } = question;
    const batch = crypto.randomUUID();
    put({ harness, batch, read, answer: asked.get()[key]?.answer });
    open.add(batch);
    const { picks, problem } = await call<{
      picks?: Extra[];
      problem?: string;
    }>(machine, {
      action: "ask",
      folder: project,
      ...question,
      level,
      batch,
    }).catch((e) => ({
      picks: undefined,
      problem: String(e).replace(/^Error: /, ""),
    }));
    open.delete(batch);
    const now = asked.get()[key];
    // Someone may have stopped it, or asked again.
    if (now?.batch !== batch) return;
    const answer = picks ? { harness, prompt, picks } : now.answer;
    put({ harness, problem, answer });
  }
  function stop() {
    const { batch, harness, answer } = all[key];
    put({ harness, answer });
    if (!batch) return;
    const say = () =>
      void call(machine, { action: "trial", operation: "stop", batch }).catch(
        () => {},
      );
    say();
    // For a session that was only about to start.
    const again = setInterval(() => {
      if (open.has(batch)) say();
      else clearInterval(again);
    }, 1000);
  }
  return { asked: all[key] as Asked | undefined, ask, stop };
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
