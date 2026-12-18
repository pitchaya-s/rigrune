import { SelectField } from "../components/FilterMenu";
import { useHarnesses } from "./preferences";
import { useState } from "react";
import { type CatalogSettings, expandPath } from "./Paths";
import { cn, line, outline } from "../components/ui";

export function RootMappings({ snapshot, save, busy }: CatalogSettings) {
  const {
    home,
    rootChoices: choices,
    catalog: { roots },
  } = snapshot;
  const { readers, compare } = useHarnesses(snapshot.harnesses);
  const rootChoices = choices.filter((dir) => {
    const names = snapshot.rootReaders?.[dir];
    return roots[dir] || !names || readers(names).length;
  });
  const firstReader = (dir: string) =>
    readers(snapshot.rootReaders?.[dir] ?? [])[0] ?? "";
  rootChoices.sort((a, b) => compare(firstReader(a), firstReader(b)));
  const [key, select] = useState(rootChoices[0]);
  const [custom, setCustom] = useState(roots[key] ?? "");
  const path = expandPath(custom, home);
  return (
    <>
      <p>
        Match folders already used by your harnesses. This changes where RigRune
        scans and deploys on this machine. It leaves files, harness settings and
        project paths in place.
      </p>
      <label>
        Default directory
        <SelectField
          label="Default directory"
          className="mt-1.5"
          disabled={busy}
          value={key}
          onChange={(next) => {
            select(next);
            setCustom(roots[next] ?? "");
          }}
          options={rootChoices.map((dir) => ({
            value: dir,
            label: "~/" + dir + (roots[dir] ? " · " + roots[dir] : ""),
          }))}
        />
      </label>
      <label>
        Custom directory
        <input
          className="mt-1.5"
          placeholder={home + "/" + key}
          disabled={busy}
          value={custom}
          onChange={(e) => setCustom(e.target.value)}
        />
      </label>
      <div className={cn(line, "justify-start gap-2")}>
        <button
          disabled={busy || !roots[key]}
          onClick={() => {
            save(
              (c) => {
                delete c.roots[key];
              },
              () => setCustom(""),
            );
          }}
        >
          Use default
        </button>
        <button
          className={outline}
          disabled={busy || !path || path === roots[key]}
          onClick={() =>
            save(
              (c) => {
                c.roots[key] = path;
              },
              () => setCustom(path),
            )
          }
        >
          Use custom directory
        </button>
      </div>
      <h3>
        Custom home directories<em>{Object.keys(roots).length}</em>
      </h3>
      {Object.entries(roots).map(([dir, path]) => (
        <button
          className="w-full justify-start wrap-anywhere"
          key={dir}
          disabled={busy}
          onClick={() => {
            select(dir);
            setCustom(path);
          }}
        >
          ~/{dir} → {path}
        </button>
      ))}
      {!Object.keys(roots).length && (
        <p>All harnesses use their default directories.</p>
      )}
    </>
  );
}
