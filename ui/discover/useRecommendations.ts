import { useEffect, useState } from "react";
import { type Machine } from "../lib/hosts";
import { documentSources, searchPage, type Source } from "./sources";
import type { Candidates } from "./recommendations";

type Feed = { batches: Candidates[]; loading: boolean; failed: boolean };
const empty: Feed = { batches: [], loading: false, failed: false };

// Each source loads independently. Changing one switch doesn't requery the others.
export function useRecommendations(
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
            const query =
              topic ??
              (source === "mcp"
                ? "tools"
                : documentSources.has(source)
                  ? "review"
                  : "skill");
            const { results } = await searchPage(machine, source, query);
            batches.push({ topic, entries: results });
          } catch {
            // Other topics and the other registry can still return matches.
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
