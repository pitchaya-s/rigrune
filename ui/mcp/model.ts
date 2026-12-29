import type { Copying } from "../library/useCopyToLibrary";
import type { Machine } from "../lib/hosts";
import type { Labels, Snapshot, Target } from "../lib/types";

export const modes = {
  dedicated: "Dedicated",
  project: "Shared per project",
  global: "Shared globally",
};
export type Mode = keyof typeof modes;
export type Entry = { name: string; path: string; standalone?: string };
export type ServerRow = {
  members?: Record<string, Entry>;
  matches: string[];
  conflicts: { id: string; reason: string }[];
  id: string;
  name: string;
  path: string;
  mode: Mode;
  idle: number;
  reason?: string;
  program?: string;
  /** Where a remote server lives, without its query. */
  address?: string | null;
  /** Read from the environment its harness runs in. */
  variables?: string[] | null;
  changed: boolean;
  /** Entries of a shared server that still start one of their own. */
  apart?: string[] | null;
  targets: Target[];
};
export type Instance = {
  id: string;
  instance: string;
  cwd: string;
  pid: number;
  memoryKiB?: number;
  clients: string[];
  mode: Mode;
  uptime: number;
  error?: string;
  time: number;
};
export type Panel = "Details" | "Matches" | "File";
export type DashboardProps = {
  update: (ids: string[], edit: (labels: Labels) => void) => void;
  deploy: (id: string) => void;
  remove?: (ids: string[]) => void;
  copying: Copying;
  busy: boolean;
  machine: Machine;
  snapshot: Snapshot;
  changed: (s: Snapshot) => void;
  setBusy: (b: boolean) => void;
};
export function memory(workers: Instance[]) {
  const kib = workers.reduce((total, w) => total + (w.memoryKiB ?? 0), 0);
  return kib ? (kib / 1024).toFixed(1) + " MiB" : "—";
}
export function uptime(seconds: number) {
  if (seconds < 60) return seconds + "s";
  const minutes = Math.floor(seconds / 60);
  return minutes < 60
    ? minutes + "m"
    : Math.floor(minutes / 60) + "h " + (minutes % 60) + "m";
}
