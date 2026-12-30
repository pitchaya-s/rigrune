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

const isFields = (value: unknown): value is Fields =>
  typeof value === "object" && value !== null && !Array.isArray(value);

/** What changed between two values that share what is the same. A list that
 * changed goes whole. */
export function diff(old: unknown, next: unknown): Patch | undefined {
  if (old === next) return;
  if (!isFields(old) || !isFields(next)) return { "=": next };
  const changed: Record<string, Patch> = {};
  // JSON has no undefined, so a field without a value is gone.
  for (const [key, value] of Object.entries(next)) {
    if (value === undefined) continue;
    const patch =
      old[key] === undefined ? { "=": value } : diff(old[key], value);
    if (patch) changed[key] = patch;
  }
  const gone = Object.keys(old).filter(
    (key) => old[key] !== undefined && next[key] === undefined,
  );
  const patch: Patch = {};
  if (Object.keys(changed).length) patch["+"] = changed;
  if (gone.length) patch["-"] = gone;
  return patch["+"] || patch["-"] ? patch : undefined;
}
