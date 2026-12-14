import { useState } from "react";

// A small per-device preference. Storage can be missing or full, so every
// access falls back to the in-memory value.
export function useStored<T>(
  key: string,
  fallback: T,
  valid: (value: unknown) => value is T,
  format: "json" | "raw" = "json",
) {
  const [value, setValue] = useState<T>(() => {
    try {
      const raw = localStorage.getItem(key);
      const saved: unknown = format === "raw" ? raw : JSON.parse(raw ?? "null");
      return valid(saved) ? saved : fallback;
    } catch {
      return fallback;
    }
  });
  function save(next: T) {
    setValue(next);
    try {
      localStorage.setItem(
        key,
        format === "raw" ? String(next) : JSON.stringify(next),
      );
    } catch {
      // Keep the choice for this session only.
    }
  }
  return [value, save, () => save(fallback)] as const;
}

export const isStrings = (value: unknown): value is string[] =>
  Array.isArray(value) && value.every((v) => typeof v === "string");
