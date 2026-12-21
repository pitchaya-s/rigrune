import { inspectLabel } from "../library/inspection";
import { ChevronRight } from "lucide-react";
import { MemberIcon } from "../components/resources/ResourceIcon";
import {
  gridHeader,
  gridRow,
  sortRows,
  useTableSort,
} from "../components/ResourceGrid";
import { useTableColumns } from "../components/useTableColumns";
import { cn, state } from "../components/ui";
import { short } from "../app/navigation";
import { usePreferences } from "../settings/preferences";
import type { Snapshot } from "../lib/types";
import {
  memory,
  modes,
  type Instance,
  type Panel,
  type ServerRow,
} from "./model";

type SortKey = "name" | "mode" | "clients" | "memory" | "status";
type Status = "Running" | "Error" | "Idle" | "Untracked";
const statusOrder: Status[] = ["Running", "Error", "Idle", "Untracked"];
const statusTone = { Running: "applied", Error: "failed", Idle: "" };

// Server and mode resize like the Resources columns. Clients and memory
// have fixed widths and drop out first when the list gets narrow.
const counts = 64 + 80;
const wideFrom = 600;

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
  const { header, width, widths, divider, resetButton } = useTableColumns(
    "mcp:column-widths",
    [140, 90, 80],
    (width, gap) => {
      const wide = width >= wideFrom;
      // Exclude the trailing column and the grid gaps.
      const space = width - 28 - (wide ? counts + 5 * gap : 3 * gap);
      return {
        space,
        defaults: [
          Math.min(300, Math.round(space * 0.45)),
          Math.min(170, Math.round(space * 0.3)),
        ],
      };
    },
  );
  const wide = width >= wideFrom;
  const [server, mode] = widths;
  const grid = {
    gridTemplateColumns: wide
      ? `${server}px ${mode}px 64px 80px minmax(80px,1fr) 28px`
      : `${server}px ${mode}px minmax(80px,1fr) 28px`,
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
    return { name: row.name, row, instances, status, clients, kib };
  });
  const { sort, heading } = useTableSort<SortKey>();
  const sorted = sortRows(details, sort, {
    name: (d) => d.name.toLowerCase(),
    mode: (d) => Object.keys(modes).indexOf(d.row.mode),
    // Busiest first. Untracked servers have no count and sort last.
    clients: (d) => -(d.clients ?? -1),
    memory: (d) => -d.kib,
    status: (d) => statusOrder.indexOf(d.status),
  });
  const column = (key: SortKey, label: string, resize?: 0 | 1) => (
    <div
      role="columnheader"
      className="relative flex min-w-0 items-center self-stretch"
    >
      {heading(key, label, key === "clients" || key === "memory")}
      {resize !== undefined && divider(resize, label)}
    </div>
  );
  return (
    <div role="table" aria-label="MCP servers">
      <div role="row" ref={header} style={grid} className={gridHeader}>
        {column("name", "Server", 0)}
        {column("mode", "Mode", 1)}
        {wide && column("clients", "Clients")}
        {wide && column("memory", "Memory")}
        {column("status", "Status")}
        <div role="columnheader" className="grid">
          <span className="sr-only">Details</span>
          {resetButton}
        </div>
      </div>
      {sorted.map(({ row, instances, status, clients, kib }) => {
        const selected = current === row.id;
        const members = Object.keys(row.members ?? {}).length;
        return (
          <div
            key={row.id}
            role="row"
            aria-selected={selected}
            style={grid}
            className={gridRow(compact, selected)}
            onClick={() => open(row.id, "Details")}
          >
            <div role="cell" className="flex min-w-0 items-center gap-2.25">
              <MemberIcon
                item={resources.get(row.id)}
                catalog={snapshot.catalog}
              />
              <span className="min-w-0">
                <button className="block max-w-full justify-start truncate p-0 text-left font-[590] text-ink hover:bg-transparent hover:text-purple">
                  {row.name}
                </button>
                {row.mode === "dedicated" && (
                  <button
                    title={inspectLabel("MCP") + " · " + row.path}
                    aria-label={inspectLabel("MCP") + " for " + row.name}
                    className="mt-0.5 block w-full truncate p-0 text-left text-[11.5px] font-normal text-muted hover:bg-transparent hover:text-purple hover:underline"
                    dir="rtl"
                    onClick={(e) => {
                      e.stopPropagation();
                      open(row.id, "File");
                    }}
                  >
                    <bdi>{short(row.path, snapshot.home)}</bdi>
                  </button>
                )}
              </span>
            </div>
            <div role="cell" className="min-w-0">
              <span className="block truncate" title={modes[row.mode]}>
                {modes[row.mode]}
              </span>
              {(members > 1 || !!row.matches?.length) && (
                <span className="mt-0.5 flex min-w-0 gap-2 text-[11.5px] whitespace-nowrap text-muted">
                  {members > 1 && <span>{members} entries</span>}
                  {!!row.matches?.length && (
                    <button
                      className="p-0 text-[11.5px] text-purple hover:bg-transparent hover:underline"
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
                {clients ?? "—"}
              </div>
            )}
            {wide && (
              <div role="cell" className="truncate text-muted tabular-nums">
                {kib ? memory(instances) : "—"}
              </div>
            )}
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
      })}
    </div>
  );
}
