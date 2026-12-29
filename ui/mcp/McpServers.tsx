import { Count } from "../components/Count";
import { SearchBox } from "../components/SearchBox";
import {
  DetailsButton,
  PageHeader,
  ResizablePanel,
} from "../components/WorkspacePanels";
import { useCallback, useEffect, useState, type ReactNode } from "react";
import { Plus, RefreshCw, Search, Server } from "lucide-react";
import {
  alert,
  cn,
  empty,
  gutter,
  headerButton,
  headerText,
  outline,
  primary,
  toolbar,
} from "../components/ui";
import { short } from "../app/navigation";
import { call } from "../lib/hosts";
import { Inspector } from "./Inspector";
import { ServerTable } from "./ServerTable";
import {
  memory,
  type DashboardProps,
  type Instance,
  type Panel,
  type ServerRow,
} from "./model";

export function McpServers(
  props: DashboardProps & {
    add: () => void;
    /** A server that was just added. */
    reveal?: string;
    discover: () => void;
    notice?: ReactNode;
  },
) {
  const { machine, snapshot, reveal } = props;
  const [rows, setRows] = useState<ServerRow[]>();
  const [workers, setWorkers] = useState<Instance[]>([]);
  const [error, setError] = useState("");
  const [statusError, setStatusError] = useState("");
  const [filter, setFilter] = useState("");
  const [matchesOnly, setMatchesOnly] = useState(false);
  const [selection, select] = useState<{ id: string; panel: Panel }>();
  const setPanel = useCallback((panel: Panel) => {
    select((current) => current && { ...current, panel });
  }, []);
  const [collapsed, collapse] = useState(false);
  const selected = rows?.find((row) => row.id === selection?.id);
  const [revision, refresh] = useState(0);
  const reload = () => refresh((n) => n + 1);
  useEffect(() => {
    let active = true;
    call<ServerRow[]>(machine, { action: "mcplist" })
      .then((data) => {
        if (active) {
          setRows(data);
          select((current) =>
            current && data.some((row) => row.id === current.id)
              ? current
              : undefined,
          );
          if (!data.some((row) => row.matches?.length)) setMatchesOnly(false);
          setError("");
        }
      })
      .catch((e) => active && setError(String(e)));
    return () => {
      active = false;
    };
  }, [machine, snapshot, revision]);
  useEffect(() => {
    let active = true;
    let timer: number;
    async function update() {
      try {
        const data = await call<Instance[]>(machine, { action: "mcpstatus" });
        if (active) {
          setWorkers(data);
          setStatusError("");
        }
      } catch (e) {
        if (active) setStatusError(String(e));
      } finally {
        if (active)
          timer = window.setTimeout(update, machine.alias ? 10000 : 3000);
      }
    }
    void update();
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [machine, revision]);
  useEffect(() => {
    if (!reveal) return;
    collapse(false);
    select({ id: reveal, panel: "Details" });
  }, [reveal]);
  const query = short(filter.trim(), snapshot.home).toLowerCase();
  const visible = rows?.filter((row) => {
    if (matchesOnly && !row.matches?.length) return false;
    return [row, ...Object.values(row.members ?? {})].some(({ name, path }) =>
      (name + " " + short(path, snapshot.home)).toLowerCase().includes(query),
    );
  });
  const matching = rows?.filter((row) => row.matches?.length).length ?? 0;
  const running = workers.filter((w) => w.pid);
  const clients = running.reduce(
    (count, worker) => count + worker.clients.length,
    0,
  );
  const open = (id: string, panel: Panel) => {
    collapse(false);
    select({ id, panel });
  };
  return (
    <div className="@container/workspace relative flex min-h-0 flex-1">
      <div
        inert={props.busy}
        className="@container flex min-w-0 flex-1 flex-col"
      >
        <PageHeader
          title="MCP servers"
          beside={
            rows && (
              <Count
                total={rows.length}
                shown={visible?.length}
                noun="server"
              />
            )
          }
        >
          <button
            className={headerButton}
            title="Refresh"
            aria-label="Refresh"
            onClick={reload}
          >
            <RefreshCw />
          </button>
          <button
            className={primary}
            title="Add an MCP server"
            aria-label="New MCP server"
            onClick={props.add}
          >
            <Plus />
            <span className={headerText}>New</span>
          </button>
          {(!selected || collapsed) && (
            <DetailsButton
              disabled={!selected && !visible?.length}
              onClick={() => {
                if (!selected && visible?.length)
                  select({ id: visible[0].id, panel: "Details" });
                collapse(false);
              }}
            />
          )}
        </PageHeader>
        <div className={cn(toolbar, gutter)}>
          <SearchBox
            label="Search MCP servers"
            placeholder="Search by name or path"
            value={filter}
            onChange={setFilter}
          />
          {(matching > 0 || matchesOnly) && (
            <button
              className="min-h-8.5 rounded-md px-2.25 py-0 aria-pressed:bg-selected"
              aria-pressed={matchesOnly}
              onClick={() => setMatchesOnly(!matchesOnly)}
            >
              {matching} with matches
            </button>
          )}
        </div>
        {props.notice}
        {(error || statusError) && (
          <p role="alert" className={cn(alert, "mx-6.5 mt-0 mb-3")}>
            {error || statusError}
          </p>
        )}
        <div className="flex-1 overflow-auto [scrollbar-width:thin]">
          {!rows && !error && (
            <p className="px-6.5 text-sm text-muted">Reading MCP servers…</p>
          )}
          {rows?.length === 0 && (
            <div className={empty}>
              <Server />
              <h2>No MCP servers yet</h2>
              <p>
                Servers in your harness settings and library folders appear
                here. You can also paste one from its setup page, or find one in
                Discover.
              </p>
              <div className="mt-1 flex flex-wrap justify-center gap-2">
                <button className={primary} onClick={props.add}>
                  Add server
                </button>
                <button className={outline} onClick={props.discover}>
                  Browse Discover
                </button>
              </div>
            </div>
          )}
          {!!rows?.length && (
            <ServerTable
              rows={visible ?? []}
              workers={workers}
              snapshot={snapshot}
              current={collapsed ? undefined : selected?.id}
              open={open}
            />
          )}
          {!!rows?.length && !visible?.length && (
            <div className={empty}>
              <Search />
              <h2>No matching servers</h2>
              <p>Try a different search or show every server.</p>
              <button
                className={outline}
                onClick={() => {
                  setFilter("");
                  setMatchesOnly(false);
                }}
              >
                Clear filters
              </button>
            </div>
          )}
        </div>
        {rows?.some((row) => row.mode !== "dedicated") && (
          <p className="m-0 border-t border-line px-6.5 py-2.5 text-xs tabular-nums max-[1150px]:px-4">
            {running.length} shared{" "}
            {running.length === 1 ? "process" : "processes"}, {clients}{" "}
            {clients === 1 ? "client" : "clients"}
            {running.length > 0 && ", " + memory(running)}
          </p>
        )}
      </div>
      {selected && selection && !collapsed && (
        <ResizablePanel
          name="mcp"
          className="w-[clamp(340px,43%,560px)] max-w-[55%] @max-[690px]/workspace:absolute @max-[690px]/workspace:inset-y-0 @max-[690px]/workspace:right-0 @max-[690px]/workspace:z-10 @max-[690px]/workspace:w-[440px] @max-[690px]/workspace:max-w-full @max-[690px]/workspace:shadow-xl"
        >
          <Inspector
            {...props}
            key={selected.id}
            row={selected}
            rows={rows ?? []}
            panel={selection.panel}
            setPanel={setPanel}
            workers={workers.filter((w) => w.id === selected.id)}
            reload={reload}
            close={() => collapse(true)}
          />
        </ResizablePanel>
      )}
    </div>
  );
}
