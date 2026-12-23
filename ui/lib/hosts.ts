import { storeDevice } from "../lib/devicePreferences";
import { invoke } from "@tauri-apps/api/core";
import type { Snapshot } from "./types";

export type Machine = { alias: string; identity?: string };
export const local: Machine = { alias: "" };
export const hostKey = (m: Machine) =>
  JSON.stringify([m.alias, m.identity ?? "local"]);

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
    ].includes(action ?? "") &&
    (machine.alias || action === "batch")
      ? "pending:" + hostKey(machine) + ":" + review
      : undefined;
  if (pending) storeDevice(pending, review!);
  const result = await invoke<T>("library", {
    request: payload,
    host: machine.alias || null,
    identity: machine.identity || null,
  }).catch((error: unknown) => {
    // The CLI and the desktop bridge can each add their own error prefix.
    const message = String(error).replace(/^(?:Error:\s*)+/, "");
    if (machine.alias && /\bunknown variant `/.test(message))
      throw `RigRune on ${machine.alias} is older and can't do this. Run \`rigrune machine update ${machine.alias}\`, then try again.`;
    throw message || "Request failed";
  });
  if (pending) storeDevice(pending, null);
  return result;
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
