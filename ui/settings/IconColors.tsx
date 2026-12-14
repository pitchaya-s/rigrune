import { ColorChoices } from "../components/resources/ColorChoices";
import { typeNames, type Kind } from "../components/resources/iconColors";
import { resolveIcon } from "../components/resources/icons";
import { ResourceIcon } from "../components/resources/ResourceIcon";
import { usePreferences } from "./preferences";

export function IconColorSettings() {
  const [colors, setColors, reset] = usePreferences().iconColors;
  return (
    <div>
      <div className="mt-5 flex items-center justify-between">
        <h3 className="m-0">Icon colors</h3>
        <button
          onClick={reset}
          disabled={!Object.keys(colors).length}
          className="text-xs text-muted"
        >
          Reset icon colors
        </button>
      </div>
      <p className="mt-1 mb-2">
        Choose a default for each resource type on this device. Individual icon
        colors take priority.
      </p>
      {(Object.keys(typeNames) as Kind[]).map((kind) => {
        const name = typeNames[kind];
        return (
          <div
            key={kind}
            className="flex flex-wrap items-center gap-3 border-b border-line py-2.5 last:border-0"
          >
            <ResourceIcon kind={kind} icon={resolveIcon({ kind, name: "" })} />
            <span className="mr-auto font-[570]">{name}</span>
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
          </div>
        );
      })}
    </div>
  );
}
