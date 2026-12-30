import { useEffect, useMemo, useState } from "react";
import { call, type Machine } from "../lib/hosts";
import type { Snapshot } from "../lib/types";
import { allSources, searchPage, sourceKinds, type Source } from "./sources";
import type { Entry, EntryKind } from "./catalog";
import { entryOf, varied, type Lacking } from "./choices";
import type { Candidates } from "./recommendations";

type Feed = { batches: Candidates[]; loading: boolean; failed: boolean };
const empty: Feed = { batches: [], loading: false, failed: false };

/** How much of what public projects choose shows before the rest. */
const most = 12;

/** What to look for before the library suggests a topic. */
const starters: Record<EntryKind, string> = {
  Skill: "skill",
  MCP: "tools",
  Plugin: "review",
  Agent: "review",
  Command: "review",
  Hook: "review",
};

/** What public projects with the technologies of your projects choose, without
 * what is in the library. Nothing leaves the machine to find these. */
export function useChoices(
  machine: Machine,
  inventory: Snapshot["inventory"],
  refresh: number,
) {
  const [entries, setEntries] = useState<Entry[]>([]);
  useEffect(() => {
    let active = true;
    call<{ projects: Lacking[]; everywhere?: Lacking }>(machine, {
      action: "suggest",
    })
      .then(({ projects, everywhere }) => {
        const all = [...projects, everywhere].flatMap((p) => p?.absent ?? []);
        if (active) setEntries(varied(all).slice(0, most).map(entryOf));
      })
      // The other recommendations don't need them.
      .catch(() => active && setEntries([]));
    return () => {
      active = false;
    };
  }, [machine, inventory, refresh]);
  return entries;
}

/** Suggestions from every enabled source. */
export function useFeeds(
  machine: Machine,
  enabled: Record<Source, boolean>,
  topics: string[],
  refresh: number,
) {
  // The list never changes, so the hooks keep their order.
  const feeds = allSources.map((source) =>
    useFeed(machine, enabled[source], source, topics, refresh),
  );
  return useMemo(
    () =>
      Object.fromEntries(
        allSources.map((source, i) => [source, feeds[i]]),
      ) as Record<Source, Feed>,
    feeds,
  );
}

// Each source loads independently. Changing one switch doesn't requery the others.
function useFeed(
  machine: Machine,
  enabled: boolean,
  source: Source,
  topics: string[],
  refresh: number,
) {
  const [feed, setFeed] = useState<Feed>(empty);
  const [first, second] = topics;
  useEffect(() => {
    if (!enabled) {
      setFeed(empty);
      return;
    }
    let active = true;
    setFeed({ ...empty, loading: true });
    async function load() {
      const batches: Candidates[] = [];
      const terms = second ? [first, second] : [first];
      await Promise.all(
        terms.map(async (topic) => {
          try {
            const query = topic ?? starters[sourceKinds[source][0]];
            const { results } = await searchPage(machine, source, query);
            batches.push({ topic, entries: results });
          } catch {
            // Other topics and the other sources can still return matches.
          }
        }),
      );
      if (active)
        setFeed({ batches, loading: false, failed: batches.length === 0 });
    }
    void load();
    return () => {
      active = false;
    };
  }, [machine, enabled, source, first, second, refresh]);
  return enabled ? feed : empty;
}
