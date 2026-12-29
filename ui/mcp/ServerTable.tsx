import { inspectLabel } from "../library/inspection";
import { readersAt } from "../library/organization";
import { useEffect, useRef } from "react";
import { ChevronRight } from "lucide-react";
import { MemberIcon } from "../components/resources/ResourceIcon";
import { FittedLogos } from "../components/harnesses/HarnessLogo";
import {
  gridHeader,
  gridRow,
  sortRows,
  useTableSort,
} from "../components/ResourceGrid";
import { useTableColumns } from "../components/useTableColumns";
import { cn, state } from "../components/ui";
import { place } from "../library/place";
import { useHarnesses, usePreferences } from "../settings/preferences";
import type { Snapshot } from "../lib/types";
import {
  memory,
  modes,
  type Instance,
  type Panel,
  type ServerRow,
} from "./model";

type SortKey = "name" | "readers" | "mode" | "clients" | "memory" | "status";
type Status = "Running" | "Error" | "Idle" | "Untracked";
const statusOrder: Status[] = ["Running", "Error", "Idle", "Untracked"];
const statusTone = { Running: "applied", Error: "failed", Idle: "" };

// Server and readers resize like the Resources columns. Only shared servers
// have a process to report on, so its columns appear with the first of them.
// Clients and memory drop out first when the list gets narrow.
const counts = 64 + 80;
const statusWidth = 84;
const wideFrom = 720;

export function ServerTable({
  rows,
  workers,
  snapshot,
  current,
  open,
}: {
  rows: ServerRow[];
  workers: Instance[];
  snapshot: Snapshot;
  current?: string;
  open: (id: string, panel: Panel) => void;
}) {
  const {
    compact: [compact],
  } = usePreferences();
  const { compare } = useHarnesses(snapshot.harnesses);
  const sharing = rows.some((row) => row.mode !== "dedicated");
  const { header, width, widths, divider, resetButton } = useTableColumns(
    "mcp:column-widths",
    [140, 60, 118],
    (width, gap) => {
      const process = !sharing
        ? 0
        : statusWidth + gap + (width >= wideFrom ? counts + 2 * gap : 0);
      // Exclude the trailing column and the grid gaps.
      const space = width - 28 - 3 * gap - process;
      return {
        space,
        defaults: [
          Math.min(320, Math.round(space * 0.46)),
          Math.min(150, Math.round(space * 0.24)),
        ],
      };
    },
  );
  const wide = sharing && width >= wideFrom;
  const [server, readers] = widths;
  const grid = {
    gridTemplateColumns: [
      `${server}px ${readers}px minmax(118px,1fr)`,
      wide && "64px 80px",
      sharing && statusWidth + "px",
      "28px",
    ]
      .filter(Boolean)
      .join(" "),
  };
  const resources = new Map(snapshot.inventory.items.map((r) => [r.id, r]));
  const details = rows.map((row) => {
    const instances = workers.filter((w) => w.id === row.id && w.pid);
    const shared = row.mode !== "dedicated";
    const status: Status = instances.length
      ? "Running"
      : workers.some((w) => w.id === row.id && w.error)
        ? "Error"
        : shared
          ? "Idle"
          : "Untracked";
    const clients =
      instances.length || shared
        ? instances.flatMap((w) => w.clients).length
        : undefined;
    const kib = instances.reduce((sum, w) => sum + (w.memoryKiB ?? 0), 0);
    // A shared server stands in for every entry connected to it. One that is
    // turned off in its file isn't.
    const all = [...new Set([row.id, ...Object.keys(row.members ?? {})])];
    const entries = all.flatMap((id) => resources.get(id) ?? []);
    const on = entries.filter((entry) => entry.scope !== "Paused");
    const readers = [
      ...new Set((on.length ? on : entries).flatMap((r) => readersAt(r))),
    ].sort(compare);
    return {
      name: row.name,
      row,
      instances,
      status,
      clients,
      kib,
      readers,
      off: entries.length - on.length,
    };
  });
  const { sort, heading } = useTableSort<SortKey>();
  const sorted = sortRows(details, sort, {
    name: (d) => d.name.toLowerCase(),
    readers: (d) => -d.readers.length,
    mode: (d) => Object.keys(modes).indexOf(d.row.mode),
    // Busiest first. Untracked servers have no count and sort last.
    clients: (d) => -(d.clients ?? -1),
    memory: (d) => -d.kib,
    status: (d) => statusOrder.indexOf(d.status),
  });
  // Bring a server opened from elsewhere into view, however far down it is.
  const focused = useRef<HTMLDivElement>(null);
  useEffect(() => {
    focused.current?.scrollIntoView({ block: "nearest" });
  }, [current]);
  const column = (key: SortKey, label: string, resize?: 0 | 1) => (
    <div
      role="columnheader"
      className="relative flex min-w-0 items-center self-stretch"
    >
      {heading(
        key,
        label,
        key === "readers" || key === "clients" || key === "memory",
      )}
      {resize !== undefined && divider(resize, label)}
    </div>
  );
  return (
    <div role="table" aria-label="MCP servers">
      <div role="row" ref={header} style={grid} className={gridHeader}>
        {column("name", "Server", 0)}
        {column("readers", "Harnesses", 1)}
        {column("mode", "Mode")}
        {wide && column("clients", "Clients")}
        {wide && column("memory", "Memory")}
        {sharing && column("status", "Status")}
        <div role="columnheader" className="grid">
          <span className="sr-only">Details</span>
          {resetButton}
        </div>
      </div>
      {sorted.map(
        ({ row, instances, status, clients, kib, readers: names, off }) => {
          const selected = current === row.id;
          const members = Object.keys(row.members ?? {}).length - off;
          return (
            <div
              key={row.id}
              ref={selected ? focused : undefined}
              role="row"
              aria-selected={selected}
              style={grid}
              className={cn(gridRow(compact, selected), "scroll-my-11")}
              onClick={() => open(row.id, "Details")}
            >
              <div role="cell" className="flex min-w-0 items-center gap-2.25">
                <MemberIcon
                  item={resources.get(row.id)}
                  catalog={snapshot.catalog}
                />
                <span className="min-w-0">
                  <button className="block max-w-full justify-start truncate p-0 text-left font-medium text-ink hover:bg-transparent hover:text-purple">
                    {row.name}
                  </button>
                  {row.mode === "dedicated" && (
                    <button
                      title={row.path}
                      aria-label={inspectLabel("MCP") + " for " + row.name}
                      className="mt-0.5 block w-full truncate p-0 text-left text-xs font-normal text-muted hover:bg-transparent hover:text-purple hover:underline"
                      dir="rtl"
                      onClick={(e) => {
                        e.stopPropagation();
                        open(row.id, "File");
                      }}
                    >
                      <bdi>{place({ ...row, kind: "MCP" }, snapshot)}</bdi>
                    </button>
                  )}
                </span>
              </div>
              <div role="cell" className="min-w-0 overflow-hidden">
                <FittedLogos names={names} width={readers} />
              </div>
              <div role="cell" className="min-w-0">
                <span
                  className="block truncate text-xs text-muted"
                  title={modes[row.mode]}
                >
                  {modes[row.mode]}
                </span>
                {(members > 1 || !!row.matches?.length) && (
                  <span className="mt-0.5 flex min-w-0 gap-2 text-xs whitespace-nowrap text-muted">
                    {members > 1 && <span>{members} entries</span>}
                    {!!row.matches?.length && (
                      <button
                        className="p-0 text-xs text-purple hover:bg-transparent hover:underline"
                        onClick={(e) => {
                          e.stopPropagation();
                          open(row.id, "Matches");
                        }}
                      >
                        {row.matches.length}{" "}
                        {row.matches.length === 1 ? "match" : "matches"}
                      </button>
                    )}
                  </span>
                )}
              </div>
              {wide && (
                <div role="cell" className="text-muted tabular-nums">
                  {clients}
                </div>
              )}
              {wide && (
                <div role="cell" className="truncate text-muted tabular-nums">
                  {kib ? memory(instances) : ""}
                </div>
              )}
              {sharing && (
                <div role="cell" className="min-w-0">
                  {status === "Untracked" ? (
                    <span
                      className="text-muted"
                      title="Each harness starts and stops its own process"
                    >
                      Per harness
                    </span>
                  ) : (
                    <span className={state(statusTone[status])}>{status}</span>
                  )}
                </div>
              )}
              <div role="cell" className="grid">
                <ChevronRight
                  aria-hidden
                  className={cn(
                    "justify-self-center text-muted",
                    !selected &&
                      "opacity-0 group-focus-within:opacity-100 group-hover:opacity-100",
                  )}
                />
              </div>
            </div>
          );
        },
      )}
    </div>
  );
}
