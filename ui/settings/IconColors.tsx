import { useState } from "react";
import { ColorChoices } from "../components/resources/ColorChoices";
import {
  palette,
  typeNames,
  type Kind,
} from "../components/resources/iconColors";
import { resolveIcon } from "../components/resources/icons";
import { ResourceIcon } from "../components/resources/ResourceIcon";
import { outline, cn } from "../components/ui";
import { usePreferences } from "./preferences";

export function IconColorSettings() {
  const [colors, setColors, reset] = usePreferences().iconColors;
  const [open, setOpen] = useState<Kind>();
  const nameOf = (color?: string) =>
    !color
      ? "Default"
      : (Object.entries(palette).find(([, c]) => c === color)?.[0] ?? color);
  return (
    <div>
      <div className="mt-5 flex items-center justify-between">
        <h3 className="m-0">Icon colors</h3>
        {Object.keys(colors).length > 0 && (
          <button onClick={reset} className="text-xs text-muted">
            Reset icon colors
          </button>
        )}
      </div>
      <p className="mt-1 mb-2">
        Set a color for each resource type. A color you gave a single resource
        stays.
      </p>
      {(Object.keys(typeNames) as Kind[]).map((kind) => {
        const name = typeNames[kind];
        return (
          <div
            key={kind}
            className="flex min-h-13 flex-wrap items-center gap-3 border-b border-line py-2 last:border-0"
          >
            <ResourceIcon kind={kind} icon={resolveIcon({ kind, name: "" })} />
            <span className="mr-auto font-medium">{name}</span>
            {open === kind ? (
              <ColorChoices
                label={name + " color"}
                value={colors[kind]}
                resetLabel={"Reset " + name + " color"}
                onChange={(color) => {
                  const next = { ...colors };
                  if (color) next[kind] = color;
                  else delete next[kind];
                  setColors(next);
                }}
              />
            ) : (
              <span className="text-sm text-muted">{nameOf(colors[kind])}</span>
            )}
            <button
              className={cn(outline, "min-h-8 text-xs")}
              aria-expanded={open === kind}
              aria-label={
                (open === kind ? "Close " : "Change ") + name + " color"
              }
              onClick={() => setOpen(open === kind ? undefined : kind)}
            >
              {open === kind ? "Done" : "Change"}
            </button>
          </div>
        );
      })}
    </div>
  );
}
