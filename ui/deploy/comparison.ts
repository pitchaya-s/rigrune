import type { Resource } from "../lib/types";
export type Digests = Record<string, string | null>;
export type Side = { items: Resource[]; digests: Digests };
export function differences(
  left: Side,
  right: Side,
  base: Record<string, string>,
) {
  const index = ({ items }: Side) => {
    const map = new Map<string, Resource[]>();
    for (const item of items) {
      if (item.kind !== "Skill" && item.kind !== "MCP") continue;
      const key = item.kind + " · " + item.name;
      const list = map.get(key) ?? [];
      list.push(item);
      map.set(key, list);
    }
    return map;
  };
  const a = index(left),
    b = index(right);
  return [...new Set([...a.keys(), ...b.keys()])].sort().map((key) => {
    const l = a.get(key) ?? [],
      r = b.get(key) ?? [];
    const x = left.digests[l[0]?.id],
      y = right.digests[r[0]?.id];
    const origin = base[key];
    const state =
      l.length > 1 || r.length > 1
        ? "Duplicate name"
        : (l.length && !x) || (r.length && !y)
          ? "Unavailable"
          : !l.length
            ? "Right only"
            : !r.length
              ? "Left only"
              : x === y
                ? "In sync"
                : !origin
                  ? "Different"
                  : x === origin
                    ? "Right changed"
                    : y === origin
                      ? "Left changed"
                      : "Conflict";
    return { key, l, r, state, shared: state === "In sync" ? x : null };
  });
}
