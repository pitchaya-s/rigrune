import { CircleAlert } from "lucide-react";
import { HarnessLogos } from "../components/harnesses/HarnessLogo";
import { short } from "../app/navigation";
import { place } from "../library/place";
import type { Snapshot } from "../lib/types";
import type { ServerRow } from "./model";

type Props = {
  row: ServerRow;
  rows: ServerRow[];
  snapshot: Snapshot;
  selected: string[];
  setSelected: (ids: string[]) => void;
  busy: boolean;
};

function Warning({ children }: { children: string }) {
  return (
    <span className="mt-1 flex items-start gap-1.5 text-xs text-warn">
      <CircleAlert aria-hidden="true" className="mt-0.5 size-3.5 shrink-0" />
      {children}
    </span>
  );
}

export function Deployments({
  row,
  rows,
  snapshot,
  selected,
  setSelected,
  busy,
}: Props) {
  const members = Object.keys(row.members ?? {}).filter((id) => id !== row.id);
  const apart = row.apart ?? [];
  const items = new Map(
    snapshot.inventory.items.map((item) => [item.id, item]),
  );
  const off = (id: string) => items.get(id)?.scope === "Paused";
  const own =
    !!row.members?.[row.id]?.standalone ||
    apart.includes(row.id) ||
    (row.mode === "dedicated" && off(row.id));
  const locations = new Map<string | null, Set<string>>();
  for (const { project, harness } of row.targets) {
    const names = locations.get(project) ?? new Set<string>();
    names.add(harness);
    locations.set(project, names);
  }
  if (
    !row.targets.length &&
    !own &&
    !members.length &&
    !row.matches?.length &&
    !row.conflicts?.length
  )
    return null;
  function entry(id: string, linked = false) {
    const item = items.get(id);
    const member = row.members?.[id];
    const source = member ?? item;
    if (!source)
      return <span>Entry unavailable. Refresh the server list.</span>;
    const names = member?.standalone
      ? [member.standalone]
      : (item?.readers ?? []);
    const shared = rows.some((r) => r.id === id && r.mode !== "dedicated");
    return (
      <span className="block min-w-0 flex-1">
        <span className="flex flex-wrap items-center gap-x-2 gap-y-1">
          <span className="font-semibold">{source.name}</span>
          {!!names.length && <HarnessLogos names={names} />}
          {(linked || (shared && id !== row.id)) && (
            <span className="ml-auto text-xs text-muted">
              {!linked
                ? "Already shared"
                : selected.includes(id)
                  ? "Linked"
                  : "Unlink"}
            </span>
          )}
        </span>
        <span className="mt-0.5 block text-xs text-muted">
          {place({ kind: "MCP", path: source.path }, snapshot)}
        </span>
        {apart.includes(id) && (
          <Warning>Still starts its own copy. Review to connect it.</Warning>
        )}
        {off(id) && (
          <span className="mt-1 block text-xs">
            Turned off in this file. Deploy its collection to turn it on.
          </span>
        )}
      </span>
    );
  }
  return (
    <fieldset
      className="mx-0 mt-3 mb-0 min-w-0 divide-y divide-line overflow-hidden rounded-lg border border-line p-0"
      disabled={busy}
      aria-label="Entries"
    >
      {Array.from(locations, ([project, names]) => (
        <div
          className="flex flex-wrap items-center justify-between gap-2 px-3 py-2.5"
          key={project ?? "home"}
        >
          <span className="font-semibold">
            {project ? short(project, snapshot.home) : "Home"}
          </span>
          <HarnessLogos names={[...names]} />
        </div>
      ))}
      {own && <div className="px-3 py-2.5">{entry(row.id)}</div>}
      {[...members, ...(row.matches ?? [])].map((id) => (
        <label
          className="my-0 flex cursor-pointer items-center gap-3 px-3 py-2.5 hover:bg-bg"
          key={id}
        >
          <input
            type="checkbox"
            data-match={row.members?.[id] ? undefined : true}
            disabled={!row.members?.[id] && !items.has(id)}
            checked={selected.includes(id)}
            onChange={(e) =>
              setSelected(
                e.target.checked
                  ? [...selected, id]
                  : selected.filter((value) => value !== id),
              )
            }
          />
          {entry(id, !!row.members?.[id])}
        </label>
      ))}

      {row.conflicts?.map(({ id, reason }) => (
        <div key={id} className="px-3 py-2.5">
          {entry(id)}
          <Warning>{reason}</Warning>
        </div>
      ))}
    </fieldset>
  );
}
