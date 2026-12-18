import { useState } from "react";
import {
  ArrowDownAZ,
  ChevronDown,
  ChevronUp,
  GripVertical,
} from "lucide-react";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import { SwitchButton } from "../components/SwitchButton";
import { cn, line, outline } from "../components/ui";
import { toggle, type Snapshot } from "../lib/types";
import { useHarnesses, usePreferences } from "./preferences";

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
        <b className="mr-auto tabular-nums">
          {visible.length} of {ordered.length} shown
        </b>
        <button
          className={outline}
          onClick={() => setOrder(names.sort((a, b) => a.localeCompare(b)))}
        >
          <ArrowDownAZ /> Sort A–Z
        </button>
        <button
          className={outline}
          disabled={visible.length === ordered.length}
          onClick={() => setHidden([])}
        >
          Show all
        </button>
      </div>
      <p className="mb-4 text-sm">
        Hidden harnesses are excluded from Usage &amp; accounts. Their files and
        active deployments stay in place. Experimental harnesses work, but their
        file locations and log formats change often, so check deployment
        previews and usage figures closely.
      </p>
      <ol className="m-0 list-none divide-y divide-line rounded-xl border border-line p-0">
        {names.map((name, i) => {
          const on = enabled(name);
          const experimental =
            harnesses.find((h) => h.name === name)?.support === "experimental";
          const last = on && visible.length === 1;
          return (
            <li
              key={name}
              className={cn(
                "flex items-center gap-3 px-4 py-2 first:rounded-t-xl last:rounded-b-xl hover:bg-bg",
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
                className="flex flex-1 cursor-grab items-center gap-3 py-1 font-[550] active:cursor-grabbing"
                onDragStart={(e) => {
                  e.dataTransfer.effectAllowed = "move";
                  e.dataTransfer.setData("text/plain", name);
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
                {experimental && (
                  <small
                    className="font-normal"
                    title="Checked less closely before each release. Report problems on GitHub."
                  >
                    Experimental
                  </small>
                )}
              </div>
              <div className="flex gap-0.5 text-muted">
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
                className="text-sm text-muted hover:text-ink"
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
