import { layoutRect } from "../lib/uiScale";
import { useLayoutEffect, useRef, useState } from "react";

export function CollectionChips({
  groups,
  width,
  open,
}: {
  groups: string[];
  width: number;
  open: (group: string) => void;
}) {
  const row = useRef<HTMLDivElement>(null);
  const [shown, setShown] = useState(1);

  // Measure natural chip widths, including borders, with the actual UI font.
  // The first label may truncate. Subsequent labels must fit in full.
  useLayoutEffect(() => {
    const el = row.current;
    if (!el || groups.length < 2) return;
    function fit() {
      const chips = el!.children;
      let used = 0;
      let n = 0;
      while (n < groups.length) {
        used += (n ? 5 : 0) + layoutRect(chips[n]).width;
        const remaining = groups.length - n - 1;
        const extra = remaining ? 5 + 8 + 8 * String(remaining).length : 0;
        if (used + extra > width) break;
        n++;
      }
      setShown(Math.max(1, n));
    }
    fit();
    document.fonts.addEventListener("loadingdone", fit);
    return () => document.fonts.removeEventListener("loadingdone", fit);
  }, [groups, width]);

  if (!groups.length) return <span />;
  const chip =
    "rounded-sm bg-bg px-1.5 py-0.75 text-xs whitespace-nowrap text-muted group-hover:bg-surface";
  return (
    <div
      className="relative flex min-w-0 items-center gap-1.25 overflow-hidden"
      title={groups.join(", ")}
    >
      {groups.length > 1 && (
        <div ref={row} aria-hidden className="invisible absolute flex w-max">
          {groups.map((group) => (
            <span key={group} className={chip}>
              {group.split("/").at(-1)}
            </span>
          ))}
        </div>
      )}
      {groups.slice(0, shown).map((group) => (
        <button
          key={group}
          className={
            chip +
            " block truncate font-normal hover:bg-[color-mix(in_srgb,var(--bg),var(--muted)_14%)] hover:text-ink"
          }
          title={"Open " + group}
          onClick={(e) => {
            e.stopPropagation();
            open(group);
          }}
        >
          {group.split("/").at(-1)}
        </button>
      ))}
      {groups.length > shown && (
        <small className="shrink-0">+{groups.length - shown}</small>
      )}
    </div>
  );
}
