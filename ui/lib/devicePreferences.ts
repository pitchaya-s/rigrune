import { invoke } from "@tauri-apps/api/core";
import { useSyncExternalStore } from "react";

// The GUI keeps a synchronous cache for React. Import pre-CLI choices once,
// then let the shared per-device file win on each launch.
const synced = "rigrune:preference-keys";
const shared =
  /^(theme$|accent$|motion$|machines$|resource:icon-colors-by-type$|mcp:column-widths$|memory:column-widths$|sessions:|library:|sidebar:|editor:|discover:|deploy:|harness:|usage:|accounts:|account:|baseline:|offline:|pending:|secrets:)/;
let ready = false;
let queue = Promise.resolve();
const known = new Set<string>();
function remember(key: string) {
  if (!known.has(key)) {
    known.add(key);
    localStorage.setItem(synced, JSON.stringify([...known]));
  }
}
function save(key: string, value: unknown) {
  queue = queue
    .then(async () => {
      await invoke("library", {
        request: { action: "setpreferences", changes: { [key]: value } },
      });
      remember(key);
    })
    .catch(() => {
      /* Read-only sessions retain their own cache. */
    });
}
const draws = new Set<() => void>();
const subscribe = (draw: () => void) => {
  draws.add(draw);
  return () => void draws.delete(draw);
};
/** What is stored under a name, or the names that start with some text. */
export const useDevice = (key: string) =>
  useSyncExternalStore(subscribe, () => localStorage.getItem(key));
export function useDeviceKeys(start: string) {
  const read = () => {
    const all = Object.keys(localStorage);
    return JSON.stringify(all.filter((key) => key.startsWith(start)));
  };
  return JSON.parse(useSyncExternalStore(subscribe, read)) as string[];
}
/** Once everything stored so far is on disk. */
export const settled = () => queue;
export function storeDevice(key: string, value: unknown) {
  if (ready && shared.test(key)) save(key, value);
  if (value === null) localStorage.removeItem(key);
  else
    localStorage.setItem(
      key,
      key.startsWith("pending:") || key === "discover:sort"
        ? String(value)
        : JSON.stringify(value),
    );
  draws.forEach((draw) => draw());
}
export async function loadDevice() {
  try {
    const saved = await invoke<Record<string, unknown>>("library", {
      request: { action: "preferences" },
    });
    if (!saved || Array.isArray(saved) || typeof saved !== "object") return;
    for (const key of JSON.parse(localStorage.getItem(synced) ?? "[]")) {
      if (typeof key !== "string" || !shared.test(key)) continue;
      known.add(key);
      if (!Object.hasOwn(saved, key)) localStorage.removeItem(key);
    }
    for (const [key, value] of Object.entries(saved)) {
      if (!shared.test(key)) continue;
      storeDevice(key, value);
      remember(key);
    }
    ready = true;
    for (const key of Object.keys(localStorage)) {
      if (!shared.test(key) || known.has(key)) continue;
      const value = localStorage.getItem(key);
      try {
        save(
          key,
          key.startsWith("pending:") || key === "discover:sort"
            ? value
            : JSON.parse(value ?? "null"),
        );
      } catch {
        /* Ignore invalid legacy values. */
      }
    }
  } catch {
    /* Older hosts and isolated demos can run without shared settings. */
  }
}
