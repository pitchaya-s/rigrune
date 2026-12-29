import { useState } from "react";
import {
  ArrowDownAZ,
  ChevronDown,
  ChevronUp,
  GripVertical,
} from "lucide-react";
import { dragLabel } from "../components/dragLabel";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import { SwitchButton } from "../components/SwitchButton";
import { cn, line, outline } from "../components/ui";
import { toggle, type Snapshot } from "../lib/types";
import { useHarnesses, usePreferences } from "./preferences";

// Ten rows of the same three buttons would drown out the names.
const onHover =
  "opacity-0 group-hover:opacity-100 group-focus-within:opacity-100";

export function HarnessSettings({ harnesses }: Pick<Snapshot, "harnesses">) {
  const {
    hiddenHarnesses: [, setHidden],
    harnessOrder: [, setOrder],
  } = usePreferences();
  const { ordered, visible, enabled, hidden } = useHarnesses(harnesses);
  const [drag, setDrag] = useState<number>();
  const [over, setOver] = useState<number>();
  const names = ordered.map((h) => h.name);

  function move(from: number, to: number) {
    const next = [...names];
    next.splice(to, 0, ...next.splice(from, 1));
    setOrder(next);
  }

  return (
    <>
      <div className={cn(line, "mb-3")}>
        <span className="mr-auto text-sm text-muted tabular-nums">
          {visible.length} of {ordered.length} shown
        </span>
        <button
          className={outline}
          onClick={() => setOrder(names.sort((a, b) => a.localeCompare(b)))}
        >
          <ArrowDownAZ /> Sort A–Z
        </button>
        {visible.length < ordered.length && (
          <button className={outline} onClick={() => setHidden([])}>
            Show all
          </button>
        )}
      </div>
      <ol className="m-0 list-none divide-y divide-hairline rounded-xl border border-line p-0">
        {names.map((name, i) => {
          const on = enabled(name);
          const last = on && visible.length === 1;
          return (
            <li
              key={name}
              className={cn(
                "group flex items-center gap-3 px-4 py-2 first:rounded-t-xl last:rounded-b-xl hover:bg-bg",
                !on && "text-muted",
                drag === i && "opacity-50",
                over === i &&
                  drag !== undefined &&
                  drag !== i &&
                  (drag > i
                    ? "shadow-[inset_0_2px_var(--purple)]"
                    : "shadow-[inset_0_-2px_var(--purple)]"),
              )}
              onDragOver={(e) => {
                if (drag === undefined) return;
                e.preventDefault();
                e.dataTransfer.dropEffect = "move";
                setOver(i);
              }}
              onDrop={(e) => {
                if (drag === undefined) return;
                e.preventDefault();
                move(drag, i);
                setOver(undefined);
                setDrag(undefined);
              }}
            >
              <div
                draggable
                className="flex flex-1 cursor-grab items-center gap-3 py-1 font-medium active:cursor-grabbing"
                onDragStart={(e) => {
                  e.dataTransfer.effectAllowed = "move";
                  e.dataTransfer.setData("text/plain", name);
                  dragLabel(e, e.currentTarget);
                  setDrag(i);
                }}
                onDragEnd={() => {
                  setDrag(undefined);
                  setOver(undefined);
                }}
              >
                <GripVertical className="size-4 text-muted" />
                <HarnessLogo
                  name={name}
                  className={cn("size-5", !on && "opacity-60")}
                />
                {name}
              </div>
              <div className={cn(onHover, "flex gap-0.5 text-muted")}>
                <button
                  aria-label={"Move " + name + " up"}
                  disabled={!i}
                  onClick={() => move(i, i - 1)}
                >
                  <ChevronUp />
                </button>
                <button
                  aria-label={"Move " + name + " down"}
                  disabled={i === names.length - 1}
                  onClick={() => move(i, i + 1)}
                >
                  <ChevronDown />
                </button>
              </div>
              <button
                className={cn(onHover, "text-sm text-muted hover:text-ink")}
                aria-label={"Show only " + name}
                disabled={last}
                onClick={() => setHidden(names.filter((n) => n !== name))}
              >
                Only
              </button>
              <SwitchButton
                title={name}
                on={on}
                disabled={last}
                set={() => setHidden(toggle(hidden, name))}
              />
            </li>
          );
        })}
      </ol>
    </>
  );
}
