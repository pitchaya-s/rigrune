export type Decision = "ask" | "block";
/** What a harness can do with these rules. */
export type Host = {
  harness: string;
  /** It is set up on this machine. */
  ready: boolean;
  /** It keeps rules in a file at all, and can ask first about one command. */
  blocks: boolean;
  asks: boolean;
  note?: string | null;
  /** Why its rules can't be read. */
  problem?: string | null;
};
type Cell = { decision: Decision; file: string; by?: string | null };
export type Rule = { command: string; harnesses: Record<string, Cell> };
export type Rules = { harnesses: Host[]; rules: Rule[] };
export type RuleChange = {
  command: string;
  harness: string;
  decision: Decision | null;
};

export const listRules = { action: "permissions", operation: "list" };
export const setRules = (changes: RuleChange[]) => ({
  action: "permissions" as const,
  operation: "set" as const,
  changes,
});
