import { CircleAlert } from "lucide-react";
import { HarnessLogos } from "../components/harnesses/HarnessLogo";
import { short } from "../app/navigation";
import type { Snapshot } from "../lib/types";
import type { ServerRow } from "./model";

type Props = {
  row: ServerRow;
  snapshot: Snapshot;
  selected: string[];
  setSelected: (ids: string[]) => void;
  busy: boolean;
};

export function Deployments({
  row,
  snapshot,
  selected,
  setSelected,
  busy,
}: Props) {
  const members = Object.keys(row.members ?? {}).filter((id) => id !== row.id);
  const locations = new Map<string | null, Set<string>>();
  for (const { project, harness } of row.targets) {
    const names = locations.get(project) ?? new Set<string>();
    names.add(harness);
    locations.set(project, names);
  }
  if (
    !row.targets.length &&
    !members.length &&
    !row.matches?.length &&
    !row.conflicts?.length
  )
    return null;
  const entries = new Map(
    snapshot.inventory.items.map((item) => [item.id, item]),
  );

  function entry(id: string, linked = false) {
    const item = entries.get(id);
    const member = row.members?.[id];
    const source = member ?? item;
    if (!source)
      return <span>Entry unavailable. Refresh the server list.</span>;
    const names = member?.standalone
      ? [member.standalone]
      : (item?.readers ?? []);
    return (
      <span className="block min-w-0 flex-1">
        <span className="flex flex-wrap items-center gap-x-2 gap-y-1">
          <span className="font-semibold">{source.name}</span>
          {!!names.length && <HarnessLogos names={names} />}
          {linked && (
            <span className="ml-auto text-xs text-muted">
              {selected.includes(id) ? "Linked" : "Unlink"}
            </span>
          )}
        </span>
        <span className="mt-0.5 block text-xs text-muted">
          {short(source.path, snapshot.home)}
        </span>
      </span>
    );
  }
  return (
    <fieldset
      className="mx-0 mt-3 mb-0 min-w-0 divide-y divide-line rounded-lg border border-line p-0"
      disabled={busy}
      aria-label="Deployment entries"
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
      {[...members, ...(row.matches ?? [])].map((id) => (
        <label
          className="my-0 flex cursor-pointer items-center gap-3 rounded-lg px-3 py-2.5 hover:bg-bg"
          key={id}
        >
          <input
            type="checkbox"
            data-match={row.members?.[id] ? undefined : true}
            disabled={!row.members?.[id] && !entries.has(id)}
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
          <div className="mt-1 flex items-start gap-1.5 text-xs text-warn">
            <CircleAlert
              aria-hidden="true"
              className="mt-0.5 size-3.5 shrink-0"
            />
            {reason}
          </div>
        </div>
      ))}
    </fieldset>
  );
}
