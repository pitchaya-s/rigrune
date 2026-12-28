/** The other half of `src/patch.rs`, which describes these. */
export type Patch = {
  "="?: unknown;
  "+"?: Record<string, Patch>;
  "-"?: string[];
  "*"?: (Keep | Change | { "=": unknown[] })[];
};
type Keep = [at: number, count: number];
type Change = [at: number, patch: Patch];
type Fields = Record<string, unknown>;

/** The value after the change. Whatever stayed the same is the same object. */
export function apply(old: unknown, patch: Patch): unknown {
  if ("=" in patch) return patch["="];
  if (patch["*"]) {
    const items = old as unknown[];
    return patch["*"].flatMap((part) => {
      if (!Array.isArray(part)) return part["="];
      const [at, what] = part;
      return typeof what === "number"
        ? items.slice(at, at + what)
        : [apply(items[at], what)];
    });
  }
  const fields = { ...(old as Fields) };
  for (const key of patch["-"] ?? []) delete fields[key];
  let added = false;
  for (const [key, change] of Object.entries(patch["+"] ?? {})) {
    added ||= !(key in fields);
    fields[key] = apply(fields[key], change);
  }
  // RigRune sends every object in this order.
  return added
    ? Object.fromEntries(
        Object.entries(fields).sort(([a], [b]) => (a < b ? -1 : 1)),
      )
    : fields;
}
