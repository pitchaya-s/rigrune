import { useEffect, useState } from "react";
import { type Machine } from "../lib/hosts";
import { allSources, searchPage, sourceKinds, type Source } from "./sources";
import type { EntryKind } from "./catalog";
import type { Candidates } from "./recommendations";

type Feed = { batches: Candidates[]; loading: boolean; failed: boolean };
const empty: Feed = { batches: [], loading: false, failed: false };

/** What to look for before the library suggests a topic. */
const starters: Record<EntryKind, string> = {
  Skill: "skill",
  MCP: "tools",
  Plugin: "review",
  Agent: "review",
  Command: "review",
  Hook: "review",
};

/** Suggestions from every enabled source. */
export function useFeeds(
  machine: Machine,
  enabled: Record<Source, boolean>,
  topics: string[],
  refresh: number,
) {
  const feeds = {} as Record<Source, Feed>;
  // The list never changes, so the hooks keep their order.
  for (const source of allSources)
    feeds[source] = useFeed(machine, enabled[source], source, topics, refresh);
  return feeds;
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
