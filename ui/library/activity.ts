import { useEffect, useState } from "react";
import { call, hostKey, type Machine } from "../lib/hosts";
import type { Resource, Snapshot } from "../lib/types";

export type ActivityItem = {
  /** When it was last used. Only the day, in UTC, before beta.3. */
  last?: string;
  uses?: Record<string, number>;
  /** Estimated tokens at the start of a session. */
  tokens?: Record<string, number>;
  /** Harnesses that load it in every session and never used it. */
  unused?: string[];
  /** The same, for one that another harness did use. */
  idle?: string[];
};
export type Activity = {
  days: number;
  /** Harnesses with recent sessions that record what they use. */
  recorded: string[];
  items: Record<string, ActivityItem>;
  /** Plugins that a harness installs itself. Missing before beta.5. */
  plugins?: Plugin[];
};
type Plugin = {
  harness: string;
  name: string;
  path: string;
  parts: Partial<Record<keyof typeof partNames, number>>;
  tokens: number;
  last?: string;
};
const partNames = {
  Skill: ["skill", "skills"],
  Agent: ["agent", "agents"],
  Command: ["command", "commands"],
  MCP: ["MCP server", "MCP servers"],
} as const;

/** Read session logs in the background once the library is on screen. */
export function useActivity(
  machine: Machine,
  harnesses: string[],
  snapshot: Snapshot | undefined,
) {
  const [state, setState] = useState<{
    key: string;
    data?: Activity;
    problem?: string;
  }>();
  const [reads, setReads] = useState(0);
  const host = hostKey(machine);
  const ready = !!snapshot;
  // A new or deleted resource changes the answer. Labels don't.
  const items = snapshot?.inventory.items.map((r) => r.id).join("\n");
  const names = harnesses.join(",");
  useEffect(() => {
    if (!ready) return;
    let live = true;
    call<Activity>(machine, {
      action: "activity",
      harnesses: names ? names.split(",") : [],
    })
      .then((data) => live && setState({ key: host, data }))
      .catch((e) => live && setState({ key: host, problem: String(e) }));
    return () => {
      live = false;
    };
  }, [host, names, items, ready, reads]);
  const current = state?.key === host ? state : undefined;
  return {
    data: current?.data,
    problem: current?.problem,
    reload: () => {
      setState(undefined);
      setReads((n) => n + 1);
    },
  };
}

/** A time in the past in words, as in "3 days ago". Days change at midnight
 * here, or in UTC for a time that is only a day. */
export function ago(time: string, now = new Date()) {
  const day = (at: Date) =>
    time.length === 10
      ? Math.floor(at.getTime() / 86400000)
      : Date.UTC(at.getFullYear(), at.getMonth(), at.getDate()) / 86400000;
  const days = day(now) - day(new Date(time));
  return days <= 0 ? "Today" : days === 1 ? "Yesterday" : days + " days ago";
}

export const listNames = (names: string[]) =>
  new Intl.ListFormat("en", { type: "disjunction" }).format(names);

export const tokenCount = (n: number) =>
  n < 1000
    ? String(n)
    : (n / 1000).toFixed(n < 10000 ? 1 : 0).replace(/\.0$/, "") + "k";

export type Loaded = {
  item: Resource;
  /** Undefined for MCP servers, whose tools aren't on disk. */
  tokens?: number;
  use?: ActivityItem;
  /** What a plugin has, as in "44 skills, 3 agents". */
  contents?: string;
};

function pluginRow({ name, path, parts, tokens, last }: Plugin): Loaded {
  const contents = Object.entries(partNames)
    .map(([kind, [one, many]]) => {
      const n = parts[kind as keyof typeof partNames];
      return n && n + " " + (n === 1 ? one : many);
    })
    .filter(Boolean)
    .join(", ");
  return {
    item: {
      id: "plugin:" + name,
      name,
      kind: "Plugins",
      path,
      description: "",
      scope: "",
      readers: [],
    },
    tokens: tokens || undefined,
    use: { last },
    contents,
  };
}

/** What a harness loads when a session starts in Home or in a project. */
export function loadedAt(
  snapshot: Snapshot,
  activity: Activity,
  harness: string,
  project: string,
): Loaded[] {
  const skills = new Set<string>();
  // Only Codex lists a skill again when another folder has the same name.
  const repeated = ({ kind, name }: Resource) => {
    if (kind !== "Skill" || harness === "Codex") return false;
    return skills.size === skills.add(name).size;
  };
  return snapshot.inventory.items
    .flatMap((item): Loaded[] => {
      const places = project ? ["Home", project] : ["Home"];
      if (!places.some((p) => item.locations?.[p]?.includes(harness)))
        return [];
      const use = activity.items[item.id];
      const tokens = use?.tokens?.[harness];
      if (!tokens && item.kind !== "MCP") return [];
      return repeated(item) ? [] : [{ item, tokens, use }];
    })
    .concat(
      (activity.plugins ?? [])
        .filter((plugin) => plugin.harness === harness)
        .map(pluginRow),
    )
    .sort(
      (a, b) =>
        (b.tokens ?? 0) - (a.tokens ?? 0) ||
        a.item.name.localeCompare(b.item.name),
    );
}
