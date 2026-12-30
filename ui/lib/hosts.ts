import { storeDevice } from "../lib/devicePreferences";
import { invoke } from "@tauri-apps/api/core";
import { apply, type Patch } from "./patch";
import type { Snapshot } from "./types";

export type Machine = { alias: string; identity?: string };
export const local: Machine = { alias: "" };
export const hostKey = (m: Machine) =>
  JSON.stringify([m.alias, m.identity ?? "local"]);

type Reply = { reply?: string; base?: string; patch?: Patch };
type Held = { number: string; library: unknown };
/** The last library from each machine. RigRune only sends what changes in it. */
const held = new Map<string, Held>();

function complete(alias: string, base: Held | undefined, result: unknown) {
  const { reply, ...rest } = (result ?? {}) as Reply;
  if (!reply) return result;
  let library: unknown = rest;
  if (rest.patch) {
    if (rest.base !== base?.number)
      throw new Error("The reply is about another library. Refresh.");
    library = apply(base!.library, rest.patch);
  }
  held.set(alias, { number: reply, library });
  return library;
}

/** Whether a machine understands a change to its catalog. Before
 * 0.1.0-beta.7, RigRune only took the whole one, and didn't number libraries. */
export const takesChanges = ({ alias }: Machine) => held.has(alias);

export async function call<T>(machine: Machine, payload: object): Promise<T> {
  const { action, review } = payload as { action?: string; review?: string };
  // Persist before sending. A dropped reply can follow a successful commit.
  const pending =
    review &&
    [
      "batch",
      "edit",
      "deleteresources",
      "replace",
      "refresh",
      "switch",
      "mcpmode",
      "mcpconsolidate",
      "mcpeditconfig",
      "compat",
      "config",
      "permissions",
      "memory",
    ].includes(action ?? "") &&
    (machine.alias || action === "batch")
      ? "pending:" + hostKey(machine) + ":" + review
      : undefined;
  if (pending) storeDevice(pending, review!);
  const base = held.get(machine.alias);
  const reply = await invoke("library", {
    request: payload,
    host: machine.alias || null,
    identity: machine.identity || null,
    base: base?.number ?? null,
  }).catch((error: unknown) => {
    // The CLI and the desktop bridge can each add their own error prefix.
    throw String(error).replace(/^(?:Error:\s*)+/, "") || "Request failed";
  });
  if (pending) storeDevice(pending, null);
  return complete(machine.alias, base, reply) as T;
}

export function checkSnapshot(snapshot: Snapshot) {
  if (
    !snapshot.catalog?.recipes ||
    !snapshot.catalog.roots ||
    !snapshot.rootChoices?.length ||
    !snapshot.memberships ||
    !Array.isArray(snapshot.inventory?.items) ||
    !Array.isArray(snapshot.assignments) ||
    !snapshot.harnesses?.some((h) => h.name === "Claude Code") ||
    !Array.isArray(snapshot.catalog.groups) ||
    !Array.isArray(snapshot.inventory.warnings) ||
    typeof snapshot.home !== "string"
  ) {
    throw new Error("The host returned an incompatible inventory.");
  }
  return snapshot;
}
export function knownMachines(): Machine[] {
  try {
    const saved = JSON.parse(
      localStorage.getItem("machines") ?? "[]",
    ) as Machine[];
    return saved.filter((m) => m.alias && m.identity);
  } catch {
    return [];
  }
}

/** What to call a machine in the middle of a sentence. */
export const inSentence = (alias: string) => alias || "this computer";

/** Links have to go through the app there, because it has only one window. */
export const inApp = () =>
  location.protocol === "tauri:" || location.hostname === "tauri.localhost";
