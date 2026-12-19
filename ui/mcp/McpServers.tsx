import { useEffect, useState } from "react";
import { ChevronRight, RefreshCw, Search, Server } from "lucide-react";
import { MemberIcon } from "../components/resources/ResourceIcon";
import {
  alert,
  bareInput,
  cn,
  empty,
  inputBox,
  line,
  outline,
  state,
  tabs,
} from "../components/ui";
import { call } from "../lib/hosts";
import { short } from "../app/navigation";
import { Inspector } from "./Inspector";
import {
  memory,
  modes,
  type DashboardProps,
  type Instance,
  type ServerRow,
} from "./model";

export function McpServers(props: DashboardProps) {
  const { machine, snapshot } = props;
  const [rows, setRows] = useState<ServerRow[]>();
  const [workers, setWorkers] = useState<Instance[]>([]);
  const [error, setError] = useState("");
  const [statusError, setStatusError] = useState("");
  const [filter, setFilter] = useState("");
  const [matchesOnly, setMatchesOnly] = useState(false);
  const [selected, select] = useState<{ row: ServerRow; matches: boolean }>();
  const [revision, refresh] = useState(0);
  const reload = () => refresh((n) => n + 1);
  useEffect(() => {
    let active = true;
    call<ServerRow[]>(machine, { action: "mcplist" })
      .then((data) => {
        if (active) {
          setRows(data);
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
  const query = filter.trim().toLowerCase();
  const visible = rows?.filter((row) => {
    if (matchesOnly && !row.matches?.length) return false;
    return [row, ...Object.values(row.members ?? {})].some(({ name, path }) =>
      (name + " " + path).toLowerCase().includes(query),
    );
  });
  const matching = rows?.filter((row) => row.matches?.length).length ?? 0;
  const running = workers.filter((w) => w.pid);
  const clients = running.reduce(
    (count, worker) => count + worker.clients.length,
    0,
  );
  const resources = new Map(snapshot.inventory.items.map((r) => [r.id, r]));
  return (
    <>
      <div className={tabs}>
        <h1 className="mr-auto">MCP servers</h1>
        <button className={outline} onClick={reload}>
          <RefreshCw />
          Refresh
        </button>
      </div>
      {(error || statusError) && (
        <p role="alert" className={alert}>
          {error || statusError}
        </p>
      )}
      {!rows && !error && <p>Reading MCP servers…</p>}
      {rows?.length === 0 && (
        <div className={empty}>
          <Server />
          <h2>No MCP servers yet</h2>
          <p>
            Install an MCP server from Discover or add a folder with an MCP
            configuration to your library.
          </p>
        </div>
      )}
      {!!rows?.length && (
        <>
          <div className={cn(line, "mb-4 flex-wrap")}>
            <div className={cn(inputBox, "w-72 max-w-full")}>
              <Search />
              <input
                type="search"
                aria-label="Search MCP servers"
                className={cn(bareInput, "min-w-0 flex-1")}
                value={filter}
                placeholder="Search by name or path"
                onChange={(e) => setFilter(e.target.value)}
              />
            </div>
            {(matching > 0 || matchesOnly) && (
              <button
                className={cn(
                  outline,
                  "aria-pressed:border-purple aria-pressed:bg-pale aria-pressed:text-purple",
                )}
                aria-pressed={matchesOnly}
                onClick={() => setMatchesOnly(!matchesOnly)}
              >
                With matches · {matching}
              </button>
            )}
            <span className="ml-auto text-sm text-muted tabular-nums">
              {running.length} shared{" "}
              {running.length === 1 ? "process" : "processes"} · {clients}{" "}
              {clients === 1 ? "client" : "clients"}{" "}
              {running.length > 0 && "· " + memory(running)}
            </span>
          </div>
          <div className="overflow-x-auto rounded-xl border border-line">
            <table className="w-full border-collapse text-left text-sm [&_td]:px-4 [&_td]:py-3 [&_th]:bg-bg [&_th]:px-4 [&_th]:py-2.5 [&_th]:text-xs [&_th]:font-semibold [&_th]:text-muted">
              <thead>
                <tr>
                  <th>Server</th>
                  <th>Mode</th>
                  <th>Clients</th>
                  <th>Memory</th>
                  <th>Status</th>
                  <th aria-label="Details" />
                </tr>
              </thead>
              <tbody>
                {visible?.map((row) => {
                  const instances = running.filter((w) => w.id === row.id);
                  const failed = workers.some(
                    (w) => w.id === row.id && w.error,
                  );
                  const shared = row.mode !== "dedicated";
                  const members = Object.keys(row.members ?? {}).length;
                  const open = () => select({ row, matches: false });
                  return (
                    <tr
                      key={row.id}
                      className="cursor-pointer border-t border-line hover:bg-bg focus-within:bg-bg"
                      onClick={open}
                    >
                      <td>
                        <button className="min-w-0 justify-start gap-2 p-0 text-left hover:bg-transparent">
                          <MemberIcon
                            item={resources.get(row.id)}
                            catalog={snapshot.catalog}
                          />
                          <span className="min-w-0">
                            <strong className="block max-w-[28vw] truncate font-semibold">
                              {row.name}
                            </strong>
                            <span
                              dir="rtl"
                              title={row.path}
                              className="mt-0.5 block max-w-[28vw] truncate text-left text-xs font-normal text-muted"
                            >
                              <bdi>{short(row.path, snapshot.home)}</bdi>
                            </span>
                          </span>
                        </button>
                      </td>
                      <td className="whitespace-nowrap">
                        {modes[row.mode]}
                        {members > 0 && (
                          <div className="mt-0.5 text-xs text-muted">
                            {members} entries
                          </div>
                        )}
                        {!!row.matches?.length && (
                          <button
                            className="mt-0.5 block p-0 text-xs text-purple hover:bg-transparent hover:underline"
                            onClick={(e) => {
                              e.stopPropagation();
                              select({ row, matches: true });
                            }}
                          >
                            {row.matches.length}{" "}
                            {row.matches.length === 1 ? "match" : "matches"}
                          </button>
                        )}
                      </td>
                      <td className="tabular-nums">
                        {instances.length || shared
                          ? instances.flatMap((w) => w.clients).length
                          : "—"}
                      </td>
                      <td className="whitespace-nowrap tabular-nums">
                        {memory(instances)}
                      </td>
                      <td>
                        {instances.length ? (
                          <span className={state("applied")}>Running</span>
                        ) : failed ? (
                          <span className={state("failed")}>Error</span>
                        ) : shared ? (
                          <span className={state("")}>Idle</span>
                        ) : (
                          <span className="text-muted">Untracked</span>
                        )}
                      </td>
                      <td>
                        <ChevronRight className="text-muted" />
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
            {!visible?.length && (
              <p className="p-5 text-center text-muted">No matching servers.</p>
            )}
          </div>
          <p className="mt-4 text-sm text-muted">
            Select a server to review sharing and connected agents. RigRune
            tracks processes it starts for shared deployments.
          </p>
        </>
      )}
      {selected && (
        <Inspector
          {...props}
          row={selected.row}
          showMatches={selected.matches}
          workers={workers.filter((w) => w.id === selected.row.id)}
          reload={reload}
          close={() => select(undefined)}
        />
      )}
    </>
  );
}
