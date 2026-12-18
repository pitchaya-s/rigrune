import { layoutRect } from "../lib/uiScale";
import { useLayoutEffect, useRef, useState } from "react";

export function CollectionChips({
  groups,
  width,
}: {
  groups: string[];
  width: number;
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
      for (; n < groups.length; n++) {
        used += (n ? 5 : 0) + layoutRect(chips[n]).width;
        const remaining = groups.length - n - 1;
        const extra = remaining ? 5 + 8 + 8 * String(remaining).length : 0;
        if (used + extra > width) break;
      }
      setShown(Math.max(1, n));
    }
    fit();
    document.fonts.addEventListener("loadingdone", fit);
    return () => document.fonts.removeEventListener("loadingdone", fit);
  }, [groups, width]);

  if (!groups.length) return <small>—</small>;
  const chip =
    "rounded-sm border border-line bg-bg px-1.75 py-1 text-[11.5px] font-[510] whitespace-nowrap text-muted";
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
        <span key={group} className={chip + " truncate"}>
          {group.split("/").at(-1)}
        </span>
      ))}
      {groups.length > shown && (
        <small className="shrink-0">+{groups.length - shown}</small>
      )}
    </div>
  );
}
