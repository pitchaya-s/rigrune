import { useState } from "react";
import { ArrowDown, ArrowUp } from "lucide-react";
import { cn, eyebrow } from "./ui";

// The Resources table layout. Other lists reuse it so rows read the same.
const row =
  "grid min-h-13.5 cursor-pointer items-center gap-3 border-b border-line pr-4.75 pl-6.5 text-sm [transition:background-color_0.12s] max-[1150px]:gap-2 max-[1150px]:px-3";

export const gridHeader = cn(
  row,
  eyebrow,
  "sticky top-0 z-1 min-h-9 cursor-default border-t bg-bg text-[10.5px]",
);

export function gridRow(compact: boolean, current: boolean, checked = false) {
  return cn(
    row,
    "group hover:bg-bg",
    compact && "min-h-10.5",
    checked && "bg-checked",
    current && "bg-pale shadow-[inset_3px_0_var(--accent)] hover:bg-pale",
  );
}

type Sort<Key> = { key: Key; desc: boolean } | undefined;

// Sort by one column, then by name, so equal values keep a stable order.
export function sortRows<Key extends string, Row extends { name: string }>(
  rows: Row[],
  sort: Sort<Key>,
  values: Record<Key, (row: Row) => string | number>,
) {
  if (!sort) return rows;
  const value = values[sort.key];
  return [...rows].sort((a, b) => {
    const [x, y] = [value(a), value(b)];
    const order =
      (x < y ? -1 : x > y ? 1 : 0) ||
      a.name.toLowerCase().localeCompare(b.name.toLowerCase());
    return sort.desc ? -order : order;
  });
}

// Each header cycles ascending, descending, then back to the scan order.
// Counts read better from the top, so their values sort high first.
export function useTableSort<Key extends string>() {
  const [sort, setSort] = useState<Sort<Key>>();
  function heading(key: Key, label: string, highFirst = false) {
    const active = sort?.key === key;
    const reversed = active && sort.desc;
    const direction = !active
      ? ""
      : reversed === highFirst
        ? "ascending"
        : "descending";
    const name = "Sort by " + label.toLowerCase();
    return (
      <button
        className={cn(
          "-mx-1.5 inline-flex min-w-0 items-center gap-1 justify-self-start rounded-[5px] px-1.5 py-1 [font:inherit] [letter-spacing:inherit] [text-transform:inherit] text-inherit hover:bg-transparent hover:text-ink [&_svg]:size-3",
          direction && "text-ink",
        )}
        title={name + (reversed ? " · click again for scan order" : "")}
        aria-label={name + (direction ? ", sorted " + direction : "")}
        onClick={() =>
          setSort(
            !active
              ? { key, desc: false }
              : reversed
                ? undefined
                : { key, desc: true },
          )
        }
      >
        <span className="truncate">{label}</span>
        {direction === "ascending" && <ArrowUp />}
        {direction === "descending" && <ArrowDown />}
      </button>
    );
  }
  return { sort, heading };
}
