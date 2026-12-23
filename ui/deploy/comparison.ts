import { storeDevice } from "../lib/devicePreferences";
import { call, local, type Machine } from "../lib/hosts";
import type { Difference, Resource } from "../lib/types";
import { hostKey, label, readStation, type Station } from "./stations";

type Kind = Resource["kind"];

/** One machine's resources, with why some of them can't be copied. */
export type Side = {
  station: Station;
  digests: Record<string, string | null>;
  /** Missing from versions that only compare skills and MCP servers. */
  problems?: Record<string, string>;
};
/** A resource on either machine. Several IDs on a side hold the same content. */
export type Row = {
  key: string;
  kind: Kind;
  name: string;
  state:
    | "Left only"
    | "Right only"
    | "Left changed"
    | "Right changed"
    | "Conflict"
    | "Different"
    | "In sync"
    | "Unavailable";
  left: string[];
  right: string[];
  shared: string | null;
};
export type Comparison = { left: Side; right: Side; rows: Row[] };

/** A machine's name inside a sentence. */
export const named = (m: Machine) => (m.alias ? label(m) : "this computer");

export const alone = ({ state }: Row) =>
  state === "Left only" || state === "Right only";
export const same = ({ state }: Row) => state === "In sync";
export const unreadable = ({ state }: Row) => state === "Unavailable";

async function read(machine: Machine): Promise<Side> {
  const station = await readStation(machine);
  return {
    station,

    ...(await call<Omit<Side, "station">>(machine, {
      action: "digests",
      version: station.data.version,
    })),
  };
}

/**
 * Reads both machines and matches their resources. What both have now is kept
 * on this desktop, to tell later which side changed.
 */
export async function compareMachines(
  machines: [Machine, Machine],
  enabled: (harness: string) => boolean,
): Promise<Comparison> {
  const [left, right] = await Promise.all(machines.map(read));
  const key = "baseline:" + machines.map(hostKey).sort().join("|");
  const base: Record<string, string> = JSON.parse(
    localStorage.getItem(key) ?? "{}",
  );
  const side = ({ station, digests, problems }: Side) => ({
    home: station.data.home,
    digests,
    problems,
    items: station.data.inventory.items
      .filter((r) => r.readers.some(enabled))
      .map(({ id, kind, name, path }) => ({ id, kind, name, path })),
  });
  const { rows } = await call<{ rows: Row[] }>(local, {
    action: "differences",
    left: side(left),
    right: side(right),
    base,
  });
  for (const row of rows) if (row.shared) base[row.key] = row.shared;
  storeDevice(key, base);
  return { left, right, rows };
}

export const find = ({ station }: Side, id?: string): Resource | undefined =>
  station.data.inventory.items.find((r) => r.id === id);

/** What a shared copy holds. Every map is left out when it is empty. */
export type Pack = {
  skills?: Record<string, Record<string, string>>;
  servers?: Record<string, unknown>;
  agents?: Record<string, string>;
  commands?: Record<string, string>;
  hooks?: Record<string, string>;
  hook_files?: Record<string, string>;
};

export async function exported({ station }: Side, ids: string[]) {
  const { package: pack } = await call<{ package: Pack }>(station.machine, {
    action: "export",
    ids,
  });
  return pack;
}

/** The files of one resource in a package, by their path inside it. */
export function files(pack: Pack, kind: Kind, name: string) {
  const { skills, servers, agents, commands, hooks, hook_files } = pack;
  if (kind === "Skill") return skills?.[name] ?? {};
  if (kind === "MCP")
    return { "": JSON.stringify(servers?.[name], null, 2) + "\n" };
  if (kind !== "Hook")
    return { "": (kind === "Agent" ? agents : commands)?.[name] ?? "" };
  const scripts = Object.entries(hook_files ?? {}).filter(([path]) =>
    path.startsWith(name + "/"),
  );
  return { "": hooks?.[name + ".json"] ?? "", ...Object.fromEntries(scripts) };
}

/** What `after` changes. Without `before`, every file is new. */
export function changes(
  before: Record<string, string> | undefined,
  after: Record<string, string>,
): Difference[] {
  return [...new Set([...Object.keys(before ?? {}), ...Object.keys(after)])]
    .filter((path) => before?.[path] !== after[path])
    .sort()
    .map((path) => ({ path, before: before?.[path], after: after[path] }));
}
