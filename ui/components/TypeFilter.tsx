import { useLayoutEffect, useRef, useState } from "react";
import { FilterMenu } from "./FilterMenu";
import { cn, seg, segButton } from "./ui";

export type TypeOption = { value: string; label: string; disabled?: boolean };

/**
 * Toggle any number of resource types. No selection shows every type, and
 * so does selecting all of them. Types that don't fit the available width
 * move into a "More" menu, which counts the hidden ones that are selected.
 */
export function TypeFilter({
  options,
  selected,
  onChange,
  disabled,
  className,
}: {
  options: TypeOption[];
  selected: string[];
  onChange: (next: string[]) => void;
  disabled?: boolean;
  className?: string;
}) {
  const row = useRef<HTMLDivElement>(null);
  const ruler = useRef<HTMLDivElement>(null);
  const [fit, setFit] = useState(options.length);
  const labels = options.map((o) => o.label).join("\n");
  useLayoutEffect(() => {
    const box = row.current;
    const copy = ruler.current;
    if (!box || !copy) return;
    // The ruler holds "All types", every option and the More button at
    // their natural widths. Show as many options as fit beside "More".
    function measure() {
      const chips = [...copy!.children] as HTMLElement[];
      const more = chips.pop()!;
      const style = getComputedStyle(copy!);
      const pad = parseFloat(style.paddingRight) || 0;
      const gap = parseFloat(style.columnGap) || 0;
      const end = (n: number) =>
        chips[n].offsetLeft + chips[n].offsetWidth + pad;
      const width = box!.clientWidth;
      const total = chips.length - 1;
      let n = total;
      if (end(total) > width) {
        n = total - 1;
        while (n > 0 && end(n) + gap + more.offsetWidth > width) n--;
      }
      setFit(n);
    }
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(box);
    observer.observe(copy);
    return () => observer.disconnect();
  }, [labels]);

  const order = options.map((o) => o.value);
  const enabled = options.filter((o) => !o.disabled).map((o) => o.value);
  function toggle(value: string) {
    const next = selected.includes(value)
      ? selected.filter((v) => v !== value)
      : [...selected, value];
    const sorted = order.filter((v) => next.includes(v));
    onChange(
      enabled.length > 1 && enabled.every((v) => sorted.includes(v))
        ? []
        : sorted,
    );
  }
  const shown = options.slice(0, fit);
  const hidden = options.slice(fit).filter((o) => !o.disabled);
  const hiddenSelected = hidden.filter((o) =>
    selected.includes(o.value),
  ).length;
  const more = (count: number) => (
    <>
      More
      {count > 0 && (
        <span className="ml-1 rounded-full bg-pale px-1.5 text-[11px] font-[600] text-purple tabular-nums">
          {count}
        </span>
      )}
    </>
  );
  const chip = (option: TypeOption, inert = false) => (
    <button
      key={option.value}
      type="button"
      tabIndex={inert ? -1 : undefined}
      className={cn(segButton, "shrink-0 whitespace-nowrap")}
      aria-pressed={selected.includes(option.value)}
      disabled={disabled || option.disabled}
      onClick={() => toggle(option.value)}
    >
      {option.label}
    </button>
  );
  const all = (inert = false) => (
    <button
      type="button"
      tabIndex={inert ? -1 : undefined}
      className={cn(segButton, "shrink-0 whitespace-nowrap")}
      aria-pressed={selected.length === 0}
      disabled={disabled}
      onClick={() => onChange([])}
    >
      All types
    </button>
  );
  return (
    <div ref={row} className={cn("relative min-w-0 flex-1", className)}>
      <div
        className={cn(seg, "w-max max-w-full")}
        role="group"
        aria-label="Filter by type"
      >
        {all()}
        {shown.map((o) => chip(o))}
        {fit < options.length && (
          <FilterMenu
            label="More types"
            value=""
            selected={selected}
            caption={more(hiddenSelected)}
            disabled={disabled || !hidden.length}
            options={hidden.map(({ value, label }) => ({ value, label }))}
            onChange={toggle}
          />
        )}
      </div>
      {/* Clipped, so the full-width copy never makes the page scroll. */}
      <div
        aria-hidden
        inert
        className="pointer-events-none invisible absolute inset-x-0 top-0 h-0 overflow-hidden"
      >
        <div ref={ruler} className={cn(seg, "absolute top-0 left-0 w-max")}>
          {all(true)}
          {options.map((o) => chip(o, true))}
          <FilterMenu
            label="More types"
            value=""
            selected={[]}
            caption={more(options.length)}
            options={[]}
            onChange={() => {}}
          />
        </div>
      </div>
    </div>
  );
}
