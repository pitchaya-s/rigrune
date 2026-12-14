import { Check, Pipette, RotateCcw } from "lucide-react";
import { cn } from "../ui";

import { palette } from "./iconColors";

export function ColorChoices({
  label,
  value,
  onChange,
  resetLabel,
}: {
  label: string;
  value?: string;
  onChange: (color?: string) => void;
  resetLabel: string;
}) {
  const custom = !!value && !Object.values(palette).includes(value);
  return (
    <div role="group" aria-label={label} className="flex items-center gap-1">
      {Object.entries(palette).map(([name, color]) => (
        <button
          type="button"
          key={color}
          title={name}
          aria-label={name}
          aria-pressed={value === color}
          className="size-7 rounded-full p-0.75 aria-pressed:ring-1 aria-pressed:ring-ink"
          onClick={() => onChange(color)}
        >
          <span
            className="grid size-full place-items-center rounded-full text-white"
            style={{ backgroundColor: color }}
          >
            {color === value && <Check className="size-3.5 stroke-[2.5]" />}
          </span>
        </button>
      ))}
      <label
        title="Custom color"
        className={cn(
          "relative m-0 grid size-7 place-items-center rounded-full border border-line focus-within:ring-2 focus-within:ring-purple",
          custom && "ring-1 ring-ink",
        )}
      >
        <Pipette className="size-3.5" />
        <input
          aria-label={"Custom " + label.toLowerCase()}
          type="color"
          value={value ?? palette.Violet}
          onChange={(e) => onChange(e.target.value)}
          className="absolute inset-0 size-full min-h-0 cursor-pointer opacity-0"
        />
      </label>
      <button
        type="button"
        className="size-7 rounded-full p-1 text-muted [&_svg]:size-3.75"
        title={resetLabel}
        aria-label={resetLabel}
        disabled={!value}
        onClick={() => onChange()}
      >
        <RotateCcw />
      </button>
    </div>
  );
}
