import { LayoutGrid, List } from "lucide-react";
import { useStored } from "../lib/stored";
import { cn, seg, segButton } from "./ui";

export type View = "grid" | "list";
const isView = (value: unknown): value is View =>
  value === "grid" || value === "list";

export function useView(key: string, fallback: View = "grid") {
  return useStored<View>(key, fallback, isView);
}

export function ViewToggle({
  label = "View",
  view,
  onChange,
  className,
}: {
  label?: string;
  view: View;
  onChange: (view: View) => void;
  className?: string;
}) {
  const button = cn(segButton, "gap-1.5 [&_svg]:size-3.5");
  return (
    <div className={cn(seg, className)} role="group" aria-label={label}>
      <button
        className={button}
        aria-pressed={view === "grid"}
        title="Grid view"
        onClick={() => onChange("grid")}
      >
        <LayoutGrid />
        Grid
      </button>
      <button
        className={button}
        aria-pressed={view === "list"}
        title="List view"
        onClick={() => onChange("list")}
      >
        <List />
        List
      </button>
    </div>
  );
}
