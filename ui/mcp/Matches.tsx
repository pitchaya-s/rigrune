import { short } from "../app/navigation";
import { cn, line, primary } from "../components/ui";
import type { Snapshot } from "../lib/types";
import type { ServerRow } from "./model";

type Props = {
  row: ServerRow;
  snapshot: Snapshot;
  others: string[];
  setOthers: (ids: string[]) => void;
  busy: boolean;
  review: () => void;
};

export function Matches({
  row,
  snapshot,
  others,
  setOthers,
  busy,
  review,
}: Props) {
  const entries = new Map(
    snapshot.inventory.items.map((item) => [item.id, item]),
  );
  const mode = row.mode === "global" ? "across all projects" : "per project";
  function entry(id: string) {
    const item = entries.get(id);
    if (!item) return <span>Entry unavailable. Refresh the server list.</span>;
    return (
      <span className="min-w-0">
        <span className="font-semibold">{item.name}</span>
        <span className="ml-2 text-muted">{item.readers.join(", ")}</span>
        <span className="mt-0.5 block text-xs text-muted">
          {short(item.path, snapshot.home)}
        </span>
      </span>
    );
  }
  return (
    <>
      {row.matches.length > 0 && (
        <>
          <p>
            Choose which entries should share <strong>{row.name}</strong> {mode}
            . Their commands and arguments match.
          </p>
          <fieldset
            className="mx-0 my-3 min-w-0 divide-y divide-line border-x-0 border-y border-line p-0"
            disabled={busy}
            aria-label="Matching entries"
          >
            {row.matches.map((id) => (
              <label
                className="my-0 flex cursor-pointer items-center gap-3 rounded-md px-2 py-3 hover:bg-bg has-checked:bg-pale"
                key={id}
              >
                <input
                  type="checkbox"
                  disabled={!entries.has(id)}
                  checked={others.includes(id)}
                  onChange={(e) =>
                    setOthers(
                      e.target.checked
                        ? [...others, id]
                        : others.filter((value) => value !== id),
                    )
                  }
                />
                {entry(id)}
              </label>
            ))}
          </fieldset>
          <p className="text-muted">
            Each harness keeps its server name. Only combine trusted, stateless
            tools. Choose Dedicated later to separate the entries.
          </p>
        </>
      )}
      {row.conflicts.length > 0 && (
        <>
          <h3 className="mt-5 mb-1">Kept separate</h3>
          {row.conflicts.map(({ id, reason }) => (
            <div key={id} className="py-2">
              {entry(id)}
              <p className="mt-1">{reason}</p>
            </div>
          ))}
        </>
      )}
      {row.matches.length > 0 && (
        <div className={cn(line, "mt-5 flex-wrap")}>
          <span className="text-muted">{others.length} selected</span>
          <button
            disabled={busy || !others.length}
            onClick={review}
            className={cn(primary, "ml-auto")}
          >
            Review consolidation
          </button>
        </div>
      )}
    </>
  );
}
