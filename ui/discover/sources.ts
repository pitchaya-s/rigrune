import { call, hostKey, type Machine } from "../lib/hosts";
import type { Entry } from "./catalog";

export const sourceNames = {
  skills: "skills.sh",
  skillsmp: "SkillsMP",
  agentskills: "AgentSkills.in",
  mcp: "MCP Registry",
};
export type Source = keyof typeof sourceNames;
type Page = { results: Entry[]; more?: boolean; source?: Source };

// SkillsMP's public quota is daily. Reuse recent searches, including requests
// in flight, without sharing queries between machines or persisting them.
const recent = new Map<string, { at: number; request: Promise<Page> }>();
export function searchPage(
  machine: Machine,
  source: Source,
  query: string,
  page = 0,
): Promise<Page> {
  const directory = source === "skillsmp" || source === "agentskills";
  const key = JSON.stringify([hostKey(machine), source, query, page]);
  const cached = recent.get(key);
  if (cached && Date.now() - cached.at < 15 * 60_000) return cached.request;
  const request = call<Page>(machine, {
    action: "search",
    query,
    mcp: source === "mcp",
    ...(directory ? { source, page } : {}),
  }).then((data) => {
    if (directory && data.source !== source)
      throw new Error(
        "Update RigRune on this machine to search " + sourceNames[source] + ".",
      );
    return {
      ...data,
      results: data.results.map((entry) => ({
        ...entry,
        sources: [sourceNames[source]],
      })),
    };
  });
  if (source === "skillsmp") {
    if (recent.size >= 32) recent.delete(recent.keys().next().value!);
    recent.set(key, { at: Date.now(), request });
    request.catch(() => recent.delete(key));
  }
  return request;
}
