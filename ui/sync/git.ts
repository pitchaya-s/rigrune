import type { Difference, Resource, Snapshot } from "../lib/types";

/** Which version of a resource wins where both sides changed it. */
export type Pick = "here" | "repository";
export type Picks = Record<string, Pick>;

export type Repository = {
  url: string;
  name: string;
  /** Sends every collection, new ones too. */
  all: boolean;
  collections: string[];
  /** Collections that stay on this computer even so. */
  left: string[];
  send: boolean;
  deployments: boolean;
  /** Whether the notes Claude Code keeps in projects sync too. Missing before
   * beta.3. */
  memory?: boolean;
  /** Whether the config for every harness syncs too. Missing before beta.6. */
  config?: boolean;
  synced: number | null;
  /** How many changes are on hold. Missing before beta.10. */
  waiting?: number;
};

/** The keys of changes that stay out of a sync, for each way they go. */
export type Hold = { incoming?: string[]; outgoing?: string[] };

/** One change, on its way to this computer or to the repository. */
export type SyncRow = {
  key: string;
  kind: Resource["kind"] | "Collection" | "Note" | "Config";
  name: string;
  change: "add" | "update" | "remove" | "organize";
  detail: string[];
  /** The GitHub repository it's from. */
  from?: string | null;
  collections?: string[];
  files?: Difference[];
  /** How many files change, where showing them all would be too much. */
  omitted?: number;
  /** Files on this computer that an update changes. */
  places?: string[];
  /** The program an MCP server starts from, where this computer hasn't got it. */
  missing?: string | null;
  /** Collections it's added to and taken out of. Missing before beta.9, like
   * the fields below. */
  joins?: string[];
  leaves?: string[];
  /** Before and after, where they differ. */
  tags?: [string[] | null, string[] | null] | null;
  /** How a collection looks before and after. */
  looks?: [Look | null, Look | null];
};
type Look = { icon: string | null; color: string | null };
export type SyncConflict = {
  key: string;
  kind: Resource["kind"] | "Note" | "Config";
  name: string;
  here: boolean;
  repository: boolean;
  files: Difference[];
  omitted?: number;
};
export type Skipped = {
  key: string;
  kind: string;
  name: string;
  from?: string | null;
  reason: string;
};
export type Suggested = { group: string; harness: string };

export type SyncPlan = {
  url: string;
  review: string;
  new: boolean;
  upToDate: boolean;
  incoming: SyncRow[];
  outgoing: SyncRow[];
  conflicts: SyncConflict[];
  held: Skipped[];
  skipped: Skipped[];
  /** Notes that take no part, in sentences. Missing before beta.3. */
  notes?: string[];
  suggested: Suggested[];
  /** Collections both sides had before they were connected. */
  joined: string[];
  /** Changes on hold since an earlier sync. Missing before beta.10, which
   * can't leave any out. */
  hold?: Hold;
  repositories: Repository[];
};
export type SyncResult = {
  sent: boolean;
  problem?: string;
  suggested: Suggested[];
  /** What was left out. */
  hold?: Hold;
  repositories: Repository[];
  snapshot: Snapshot;
};

/** "a", "a and b" or "a, b and 3 more". */
export function named(names: string[], most = 3) {
  if (names.length <= 1) return names.join("");
  if (names.length > most)
    return `${names.slice(0, most).join(", ")} and ${names.length - most} more`;
  return names.slice(0, -1).join(", ") + " and " + names.at(-1);
}
export const counted = (n: number, noun: string) =>
  `${n} ${noun}${n === 1 ? "" : "s"}`;
