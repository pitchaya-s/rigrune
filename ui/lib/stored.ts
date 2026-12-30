import { storeDevice } from "./devicePreferences";
import { useState } from "react";

function read(key: string, format: "json" | "raw"): unknown {
  try {
    const raw = localStorage.getItem(key);
    return format === "raw" ? raw : JSON.parse(raw ?? "null");
  } catch {
    return undefined;
  }
}

// A small per-device preference. Storage can be missing or full, so every
// access falls back to the in-memory value.
export function useStored<T>(
  key: string,
  fallback: T,
  valid: (value: unknown) => value is T,
  format: "json" | "raw" = "json",
) {
  const [value, setValue] = useState<T>(() => {
    const saved = read(key, format);
    return valid(saved) ? saved : fallback;
  });
  function save(next: T) {
    setValue(next);
    try {
      storeDevice(key, next);
    } catch {
      // Keep the choice for this session only.
    }
  }
  return [value, save, () => save(fallback)] as const;
}

export const isStrings = (value: unknown): value is string[] =>
  Array.isArray(value) && value.every((v) => typeof v === "string");
