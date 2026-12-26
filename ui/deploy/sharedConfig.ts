export type Choice = { id: string; label: string };
export type Setting = {
  id: string;
  name: string;
  about: string;
  /** `text` is whatever each harness calls it, so it has no shared value. */
  kind: "choice" | "switch" | "days" | "text";
  choices: Choice[];
};
type Host = {
  harness: string;
  /** It is set up on this machine. */
  ready: boolean;
  note?: string | null;
  /** Why its settings can't be read. */
  problem?: string | null;
};
/** One setting of one harness. */
export type Cell = {
  now: { value: string | null; label: string | null };
  /** Whether it is as the config says. Unset when the config says nothing. */
  met: boolean | null;
  /** Why it can't be what the config says. */
  why?: string | null;
  /** Why the harness has no such setting. */
  none?: string | null;
  /** The values it doesn't have, with the reason. */
  refused?: Record<string, string>;
};
type Values = Record<string, string>;
export type Config = {
  file: string;
  exists: boolean;
  problem?: string | null;
  groups: { name: string; settings: Setting[] }[];
  harnesses: Host[];
  shared: Values;
  /** What differs on purpose, by harness. */
  own: Record<string, Values>;
  cells: Record<string, Record<string, Cell>>;
};
/** Without a harness it is for all of them. Null takes it out of the config. */
export type ConfigChange = {
  setting: string;
  harness: string | null;
  value: string | null;
};

export const listConfig = { action: "config", operation: "list" };
export const setConfig = (
  changes: ConfigChange[],
  harnesses: string[],
  all = false,
) => ({
  action: "config" as const,
  operation: "set" as const,
  changes,
  harnesses,
  all,
});

/** The value that leaves a setting to each harness. */
export const fallback = "default";
export const days = ["7", "30", "90", "365", "forever"];

export function labelOf(setting: Setting, value: string) {
  if (value === fallback) return "Default";
  if (setting.kind === "days")
    return value === "forever"
      ? "Forever"
      : value + (value === "1" ? " day" : " days");
  return setting.choices.find((c) => c.id === value)?.label ?? value;
}

/** Why a harness can't take this value, if it can't. */
export const refusal = (setting: Setting, cell: Cell, value: string) =>
  cell.none ??
  cell.refused?.[setting.kind === "days" && value !== "forever" ? "30" : value];
