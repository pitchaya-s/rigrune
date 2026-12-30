import {
  storeDevice,
  useDevice,
  useDeviceKeys,
} from "../lib/devicePreferences";
import {
  hostKey,
  call,
  checkSnapshot,
  local,
  type Machine,
} from "../lib/hosts";
import type { Decision, Snapshot, Target } from "../lib/types";
export type Station = { machine: Machine; data: Snapshot };
export function label(m: Machine) {
  return m.alias || "This computer";
}
export { hostKey };
export type Choice = {
  target: Target;
  action: "enable" | "disable" | "refresh";
  adopt: boolean;
  exclude?: string[];
  /** Answers about files already at the destination, by conflict key. */
  existing?: Record<string, Decision>;
};
export type Row = Choice & { station: Station };
export const rowKey = (machine: Machine, t: Target) =>
  JSON.stringify([hostKey(machine), t.group, t.project, t.harness]);

export async function readStation(machine: Machine): Promise<Station> {
  const data = checkSnapshot(await call<Snapshot>(machine, { action: "scan" }));
  if (
    machine.alias &&
    (!machine.identity || machine.identity !== data.identity)
  )
    throw new Error("Installation identity changed. Reconnect from Machines.");
  return { machine, data };
}
export function machineChoices(stations: Station[], rows: Row[]) {
  return stations
    .map((station) => ({
      station,
      choices: rows
        .filter(
          (r) =>
            hostKey(r.station.machine) === hostKey(station.machine) &&
            r.station.data.version === station.data.version,
        )
        .map(({ target, action, adopt, exclude }) => ({
          target,
          action,
          adopt,
          exclude,
        })),
    }))
    .filter((set) => set.choices.length);
}
export type SavedInventory = {
  time: number;
  resources: string[];
  active: (Target | string)[];
  readers?: string[][];
};
const saved = (m?: Machine) => "offline:" + (m ? hostKey(m) : "");
export function useInventory(m?: Machine): SavedInventory | undefined {
  const text = useDevice(saved(m));
  try {
    return JSON.parse(text ?? "null") ?? undefined;
  } catch {
    return undefined;
  }
}
/** The machines with an offline list. */
export function useInventories() {
  const keys = useDeviceKeys(saved());
  return (m: Machine) => keys.includes(saved(m));
}
export function rememberInventory({ machine, data }: Station) {
  const summary: SavedInventory = {
    time: Date.now(),
    resources: data.inventory.items.map((r) => r.name + " · " + r.kind),
    readers: data.inventory.items.map((r) => r.readers),
    active: data.assignments.map((a) => a.target),
  };
  storeDevice(saved(machine), summary);
}
export function forgetInventory(m: Machine) {
  storeDevice(saved(m), null);
}

export function forgetMachine(m: Machine) {
  // Delete RigRune's connection settings and end a pairing, if any.
  void call(local, {
    action: "machine",
    operation: "forget",
    alias: m.alias,
    identity: m.identity ?? null,
  }).catch(() => {});
  forgetInventory(m);
  const id = hostKey(m);
  for (const key of Object.keys(localStorage)) {
    if (
      key.startsWith("pending:" + id + ":") ||
      (key.startsWith("baseline:") && key.slice(9).split("|").includes(id))
    )
      storeDevice(key, null);
  }
}
