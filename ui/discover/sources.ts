import { call, hostKey, type Machine } from "../lib/hosts";
import type { Entry, EntryKind } from "./catalog";

export const sourceNames = {
  skills: "skills.sh",
  skillsmp: "SkillsMP",
  agentskills: "AgentSkills.in",
  copilot: "Awesome Copilot",
  plugins: "Claude Code plugins",
  aitmpl: "aitmpl.com",
  claudeskills: "claudeskills.info",
  mcp: "MCP Registry",
  github: "GitHub MCP Registry",
  docker: "Docker MCP Catalog",
};
export type Source = keyof typeof sourceNames;
export const allSources = Object.keys(sourceNames) as Source[];
/** What each source lists. */
export const sourceKinds: Record<Source, EntryKind[]> = {
  skills: ["Skill"],
  skillsmp: ["Skill"],
  agentskills: ["Skill"],
  copilot: ["Skill"],
  plugins: ["Plugin"],
  aitmpl: ["Agent", "Command", "Hook"],
  claudeskills: ["Agent", "Command"],
  mcp: ["MCP"],
  github: ["MCP"],
  docker: ["MCP"],
};
/** The first two came before the others, and answer without their name. */
const unnamed = new Set<Source>(["skills", "mcp"]);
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
  const directory = !unnamed.has(source);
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
      throw new Error("Unknown skill source");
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

/** Whether a machine's RigRune is too old to know this source. */
export const unknownSource = (error: unknown) =>
  String(error).includes("Unknown skill source");
