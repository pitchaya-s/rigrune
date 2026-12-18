import { uiScale } from "../lib/uiScale";
import { useLayoutEffect, useRef, useState } from "react";
import { RotateCcw } from "lucide-react";
import { useStored } from "../lib/stored";

// The first two tracks keep their chosen pixel widths. Collections fills the
// rest. Clamp to the available space without overwriting a wider saved layout.
type Widths = [number, number];
const minimum = [145, 100, 112];
const clamp = (value: number, low: number, high: number) =>
  Math.max(low, Math.min(value, high));

// Icons are 16px wide with 6px between them. Allow another 6px before +N.
const iconWidth = (n: number) => n * 22 - 6;
const countWidth = (n: number) => 8 + String(n).length * 8;

function fitReaders(width: number, count: number) {
  if (iconWidth(count) <= width) return count;
  let shown = Math.floor(width / 22);
  while (shown && shown * 22 + countWidth(count - shown) > width) shown--;
  return shown;
}

export function useResourceColumns(maxReaders: number) {
  const header = useRef<HTMLDivElement>(null);
  const [space, setSpace] = useState(600);
  const [saved, save, reset] = useStored<Widths | null>(
    "library:column-widths",
    null,
    (v): v is Widths | null =>
      v === null ||
      (Array.isArray(v) && v.length === 2 && v.every(Number.isFinite)),
  );
  const [draft, setDraft] = useState<Widths>();
  const drag = useRef<{ x: number; start: Widths } | null>(null);

  useLayoutEffect(() => {
    const el = header.current!;
    const observer = new ResizeObserver(([entry]) => {
      // Exclude the checkbox, star and the four responsive grid gaps.
      const gap = parseFloat(getComputedStyle(el).columnGap);
      const width = Math.floor(entry.contentRect.width - 18 - 28 - 4 * gap);
      if (width > 0) setSpace(width);
    });
    observer.observe(el);
    return () => observer.disconnect();
  }, []);

  const chosen = draft ?? saved;
  const resource = clamp(
    chosen?.[0] ?? Math.min(280, Math.round(space * 0.37)),
    minimum[0],
    space - minimum[1] - minimum[2],
  );
  const readers = clamp(
    chosen?.[1] ??
      Math.min(
        iconWidth(maxReaders) + 4,
        6 * 22 + countWidth(maxReaders - 6),
        Math.round(space * 0.26),
      ),
    minimum[1],
    space - resource - minimum[2],
  );
  const widths: Widths = [resource, readers];

  function divider(index: 0 | 1, label: string) {
    const max = space - minimum[2] - (index === 0 ? minimum[1] : resource);
    function resize(start: Widths, delta: number): Widths {
      const next: Widths = [...start];
      next[index] = clamp(
        Math.round(start[index] + delta),
        minimum[index],
        max,
      );
      if (index === 0)
        next[1] = Math.max(minimum[1], start[0] + start[1] - next[0]);
      return next;
    }
    return (
      <div
        role="separator"
        tabIndex={0}
        aria-label={"Resize " + label}
        aria-orientation="vertical"
        aria-valuemin={minimum[index]}
        aria-valuemax={max}
        aria-valuenow={widths[index]}
        aria-valuetext={widths[index] + " pixels"}
        title="Drag or use arrow keys to resize. Double-click to reset all widths."
        className="absolute top-0 -right-3 z-1 flex h-full w-3 cursor-col-resize touch-none items-center justify-center select-none after:h-4 after:w-0.5 after:rounded-full after:bg-muted/40 hover:after:bg-purple focus-visible:after:bg-purple active:after:bg-purple max-[1150px]:-right-2.5"
        onPointerDown={(e) => {
          if (!e.isPrimary || e.button !== 0) return;
          e.preventDefault();
          e.currentTarget.setPointerCapture(e.pointerId);
          drag.current = { x: e.clientX, start: widths };
        }}
        onPointerMove={(e) => {
          const d = drag.current;
          if (d && e.currentTarget.hasPointerCapture(e.pointerId))
            setDraft(resize(d.start, (e.clientX - d.x) / uiScale()));
        }}
        onPointerUp={(e) => {
          const d = drag.current;
          if (
            d &&
            e.currentTarget.hasPointerCapture(e.pointerId) &&
            e.clientX !== d.x
          )
            save(resize(d.start, (e.clientX - d.x) / uiScale()));
        }}
        onLostPointerCapture={() => {
          drag.current = null;
          setDraft(undefined);
        }}
        onDoubleClick={reset}
        onKeyDown={(e) => {
          if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return;
          e.preventDefault();
          save(resize(widths, e.key === "ArrowLeft" ? -10 : 10));
        }}
      />
    );
  }

  return {
    header,
    grid: {
      gridTemplateColumns: `18px ${resource}px ${readers}px minmax(112px,1fr) 28px`,
    },
    divider,
    readerLimit: (count: number) => fitReaders(readers, count),
    collectionWidth: space - resource - readers,
    resetButton: saved && (
      <button
        title="Reset column widths"
        aria-label="Reset column widths"
        className="justify-self-center p-1 hover:text-ink [&_svg]:size-3.5"
        onClick={reset}
      >
        <RotateCcw />
      </button>
    ),
  };
}
