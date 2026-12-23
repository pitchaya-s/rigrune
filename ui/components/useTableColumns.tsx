import { useLayoutEffect, useRef, useState } from "react";
import { RotateCcw } from "lucide-react";
import { uiScale } from "../lib/uiScale";
import { useStored } from "../lib/stored";

// Two tracks keep their chosen pixel widths and one flexible track fills the
// rest. Clamp to the available space without overwriting a wider saved layout.
type Widths = [number, number];
const clamp = (value: number, low: number, high: number) =>
  Math.max(low, Math.min(value, high));

export function useTableColumns(
  storageKey: string,
  minimum: [number, number, number],
  // Space shared by the three tracks, and default widths for the first two.
  layout: (width: number, gap: number) => { space: number; defaults: Widths },
) {
  const header = useRef<HTMLDivElement>(null);
  const [{ width, gap }, measure] = useState({ width: 600, gap: 12 });
  const [saved, save, reset] = useStored<Widths | null>(
    storageKey,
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
      const width = Math.floor(entry.contentRect.width);
      // A hidden page measures zero. Keep the last real layout.
      if (width > 0)
        measure({ width, gap: parseFloat(getComputedStyle(el).columnGap) });
    });
    observer.observe(el);
    return () => observer.disconnect();
  }, []);

  const { space, defaults } = layout(width, gap);
  const chosen = draft ?? saved ?? defaults;
  const first = clamp(chosen[0], minimum[0], space - minimum[1] - minimum[2]);
  const second = clamp(chosen[1], minimum[1], space - first - minimum[2]);
  const widths: Widths = [first, second];

  function divider(index: 0 | 1, label: string) {
    const max = space - minimum[2] - (index === 0 ? minimum[1] : first);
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
        className="absolute top-0 -right-3 z-1 flex h-full w-3 cursor-col-resize touch-none items-center justify-center select-none after:h-4 after:w-0.5 after:rounded-full group-hover/header:after:bg-muted/40 hover:after:bg-purple! focus-visible:after:bg-purple active:after:bg-purple max-[1150px]:-right-2.5"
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
    width,
    widths,
    remaining: space - first - second,
    divider,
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
