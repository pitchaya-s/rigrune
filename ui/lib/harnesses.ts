import type { Snapshot } from "./types";

function harnessName(reader: string) {
  return reader === "Copilot CLI" || reader === "Copilot · VS Code"
    ? "GitHub Copilot"
    : reader;
}

export function harnessLayout(
  all: Snapshot["harnesses"],
  hidden: string[],
  order: string[],
) {
  // New harnesses follow the saved order in the host's default order.
  const names = [...new Set([...order, ...all.map((h) => h.name)])];
  const rank = new Map(names.map((name, i) => [name, i]));
  const position = (name: string) =>
    rank.get(harnessName(name)) ?? names.length;
  const compare = (a: string, b: string) =>
    position(a) - position(b) || a.localeCompare(b);
  const ordered = [...all].sort((a, b) => compare(a.name, b.name));
  const excluded = new Set(hidden);
  // An older host might lack every selected harness.
  if (ordered.length && ordered.every((h) => excluded.has(h.name)))
    excluded.delete(ordered[0].name);
  const enabled = (name: string) => !excluded.has(harnessName(name));
  const visible = ordered.filter((h) => enabled(h.name));
  const readers = (list: string[]) => list.filter(enabled).sort(compare);
  const preferred =
    !order.length && visible.some((h) => h.name === "Claude Code")
      ? "Claude Code"
      : visible[0]?.name;
  return {
    preferred,
    ordered,
    visible,
    enabled,
    readers,
    compare,
    hidden: [...excluded],
  };
}

// Visibility is local to the UI. Keep the original snapshot for synchronization,
// deployment reviews, and operations that need every assignment.
export function libraryView(
  source: Snapshot,
  layout: ReturnType<typeof harnessLayout>,
): Snapshot {
  const { readers, enabled, compare, visible } = layout;
  const items = source.inventory.items.flatMap((item) => {
    const names = readers(item.readers);
    if (!names.length) return [];
    const locations =
      item.locations &&
      Object.fromEntries(
        Object.entries(item.locations)
          .map(([key, values]) => [key, readers(values)] as const)
          .filter(([, values]) => values.length),
      );
    return [{ ...item, readers: names, locations }];
  });
  return {
    ...source,
    harnesses: visible,
    inventory: { ...source.inventory, items },
    assignments: source.assignments
      .filter((a) => enabled(a.target.harness))
      .sort((a, b) => compare(a.target.harness, b.target.harness)),
  };
}
