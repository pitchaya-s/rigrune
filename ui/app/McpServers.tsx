import { useEffect, useState } from "react";
import {
  ChevronRight,
  RefreshCw,
  RotateCw,
  Search,
  Server,
} from "lucide-react";
import { Dialog } from "../components/Dialog";
import { MemberIcon } from "../components/resources/ResourceIcon";
import {
  alert,
  bareInput,
  change,
  cn,
  empty,
  inputBox,
  line,
  outline,
  primary,
  state,
  tabs,
} from "../components/ui";
import { call, checkSnapshot, type Machine } from "../lib/hosts";
import type { Plan, Snapshot, Target } from "../lib/types";
import { short } from "./navigation";

const modes = {
  dedicated: "Dedicated",
  project: "Shared per project",
  global: "Shared globally",
};
type Mode = keyof typeof modes;
type ServerRow = {
  id: string;
  name: string;
  path: string;
  mode: Mode;
  idle: number;
  reason?: string;
  program?: string;
  changed: boolean;
  targets: Target[];
};
type Instance = {
  id: string;
  instance: string;
  cwd: string;
  pid: number;
  memoryKiB?: number;
  clients: string[];
  mode: Mode;
  uptime: number;
  error?: string;
  time: number;
};
type Props = {
  machine: Machine;
  snapshot: Snapshot;
  changed: (s: Snapshot) => void;
  setBusy: (b: boolean) => void;
};
function memory(workers: Instance[]) {
  const kib = workers.reduce((total, w) => total + (w.memoryKiB ?? 0), 0);
  return kib ? (kib / 1024).toFixed(1) + " MiB" : "—";
}
function uptime(seconds: number) {
  if (seconds < 60) return seconds + "s";
  const minutes = Math.floor(seconds / 60);
  return minutes < 60
    ? minutes + "m"
    : Math.floor(minutes / 60) + "h " + (minutes % 60) + "m";
}

export function McpServers(props: Props) {
  const { machine, snapshot } = props;
  const [rows, setRows] = useState<ServerRow[]>();
  const [workers, setWorkers] = useState<Instance[]>([]);
  const [error, setError] = useState("");
  const [statusError, setStatusError] = useState("");
  const [filter, setFilter] = useState("");
  const [selected, select] = useState<ServerRow>();
  const [revision, refresh] = useState(0);
  const reload = () => refresh((n) => n + 1);
  useEffect(() => {
    let active = true;
    call<ServerRow[]>(machine, { action: "mcplist" })
      .then((data) => {
        if (active) {
          setRows(data);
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
  const visible = rows?.filter((r) =>
    (r.name + " " + r.path).toLowerCase().includes(filter.trim().toLowerCase()),
  );
  const running = workers.filter((w) => w.pid);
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
            <span className="text-sm text-muted tabular-nums">
              {running.length} shared{" "}
              {running.length === 1 ? "process" : "processes"} ·{" "}
              {running.flatMap((w) => w.clients).length}{" "}
              {running.flatMap((w) => w.clients).length === 1
                ? "client"
                : "clients"}{" "}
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
                  return (
                    <tr
                      key={row.id}
                      className="cursor-pointer border-t border-line hover:bg-bg focus-within:bg-bg"
                      onClick={() => select(row)}
                    >
                      <td>
                        <button
                          onClick={() => select(row)}
                          className="min-w-0 justify-start gap-2 p-0 text-left hover:bg-transparent"
                        >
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
                      <td className="whitespace-nowrap">{modes[row.mode]}</td>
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
          row={selected}
          workers={workers.filter((w) => w.id === selected.id)}
          reload={reload}
          close={() => select(undefined)}
        />
      )}
    </>
  );
}

function Inspector({
  machine,
  snapshot,
  row,
  workers,
  changed,
  setBusy,
  reload,
  close,
}: Props & {
  row: ServerRow;
  workers: Instance[];
  reload: () => void;
  close: () => void;
}) {
  const [mode, setMode] = useState(row.mode);
  const [idle, setIdle] = useState(String(row.idle));
  const [busy, working] = useState(false);
  const [plan, preview] = useState<Plan>();
  const [restart, confirm] = useState<string>();
  const [error, problem] = useState("");
  const shared = mode !== "dedicated";
  const seconds = shared ? Number(idle) : row.idle;
  const dirty =
    mode !== row.mode || (shared && (seconds !== row.idle || row.changed));
  async function perform(action: () => Promise<void>) {
    working(true);
    setBusy(true);
    problem("");
    try {
      await action();
    } catch (e) {
      problem(String(e));
      preview(undefined);
    } finally {
      working(false);
      setBusy(false);
    }
  }
  function review() {
    const payload = { action: "mcpmode", id: row.id, mode, idle: seconds };
    void perform(async () => {
      if (!plan) preview(await call<Plan>(machine, payload));
      else {
        changed(
          checkSnapshot(
            await call<Snapshot>(machine, { ...payload, review: plan.review }),
          ),
        );
        reload();
        close();
      }
    });
  }
  return (
    <Dialog
      title={plan ? "Review sharing" : row.name}
      busy={busy}
      close={close}
      className="w-[min(550px,94%)] text-sm wrap-anywhere"
    >
      {error && (
        <p className={alert} role="alert">
          {error}
        </p>
      )}
      {plan ? (
        <div className="space-y-2">
          {plan.changes.map((msg, i) => (
            <div key={i} className={change}>
              {msg}
            </div>
          ))}
          {plan.blocked.map((msg, i) => (
            <div key={i} className={alert}>
              {msg}
            </div>
          ))}
          <p className="my-4 text-muted">
            Reconnect your agents to use the new configuration. Existing
            sessions keep their current server.
          </p>
          <div className={line}>
            <button disabled={busy} onClick={() => preview(undefined)}>
              Back
            </button>
            <button
              disabled={busy || !!plan.blocked.length}
              className={primary}
              onClick={review}
            >
              Apply changes
            </button>
          </div>
        </div>
      ) : (
        <>
          <p className="text-muted">{short(row.path, snapshot.home)}</p>
          {row.program && (
            <p className="mt-2">
              Program{" "}
              <span className="ml-1 font-mono text-ink">{row.program}</span>
            </p>
          )}
          <h3 className="mt-5 mb-2">Deployment mode</h3>
          <div
            className="space-y-1.5"
            role="group"
            aria-label="Deployment mode"
          >
            {(Object.keys(modes) as Mode[]).map((m) => (
              <button
                key={m}
                className="w-full justify-start gap-3 border border-line px-3 py-2.5 text-left aria-pressed:border-purple aria-pressed:bg-pale"
                aria-pressed={mode === m}
                disabled={busy || (m !== "dedicated" && !!row.reason)}
                onClick={() => setMode(m)}
              >
                <span
                  className={cn(
                    "size-3.5 shrink-0 rounded-full border border-muted",
                    mode === m && "border-4 border-purple bg-surface",
                  )}
                />
                <span>
                  {modes[m]}
                  <small className="mt-0.5 block font-normal text-muted">
                    {m === "dedicated"
                      ? "Each harness starts its own server."
                      : m === "project"
                        ? "Share in a registered project, or by working directory elsewhere."
                        : "Share across directories and run from your home folder."}
                  </small>
                </span>
              </button>
            ))}
          </div>
          {row.reason && <p className="mt-3 text-muted">{row.reason}</p>}
          {row.changed && (
            <p className={alert}>
              The source changed. Review it to update the deployed command.
            </p>
          )}
          {shared && (
            <>
              <label className={cn(line, "my-3")}>
                Idle timeout in seconds
                <input
                  className="w-28"
                  disabled={busy}
                  type="number"
                  min={1}
                  max={86400}
                  value={idle}
                  onChange={(e) => setIdle(e.target.value)}
                />
              </label>
              <p className={alert}>
                Use only trusted, stateless tools. Clients share server state
                and any access the server has on this machine.
              </p>
            </>
          )}
          <h3 className="mt-5 mb-1.5">Managed deployments</h3>
          {row.targets.length ? (
            row.targets.map((t, i) => (
              <div className="py-1" key={i}>
                {t.harness} ·{" "}
                {t.project ? short(t.project, snapshot.home) : "Home"} ·{" "}
                {t.group}
              </div>
            ))
          ) : (
            <p className="text-muted">
              Deploy this server through a collection to use the selected mode.
              Unmanaged entries stay dedicated.
            </p>
          )}
          {workers.length > 0 && (
            <h3 className="mt-5 mb-2">Shared processes</h3>
          )}
          {workers.map((w) =>
            w.error ? (
              <p key={w.instance} className={alert}>
                {new Date(w.time * 1000).toLocaleString()} · {w.error}
              </p>
            ) : (
              <div key={w.instance} className={cn(change, "mb-2")}>
                <p>
                  {short(w.cwd, snapshot.home)} · {modes[w.mode]}
                </p>
                <p className="text-muted">
                  PID {w.pid} · {memory([w])} · {uptime(w.uptime)}
                </p>
                <div className={cn(line, "mt-2 flex-wrap")}>
                  {w.clients.join(", ") || "No clients"}
                  {restart === w.instance ? (
                    <>
                      <button
                        disabled={busy}
                        onClick={() => confirm(undefined)}
                      >
                        Cancel
                      </button>
                      <button
                        className={outline}
                        disabled={busy}
                        onClick={() =>
                          void perform(async () => {
                            await call(machine, {
                              action: "mcprestart",
                              instance: w.instance,
                            });
                            confirm(undefined);
                            reload();
                          })
                        }
                      >
                        Disconnect and restart
                      </button>
                    </>
                  ) : (
                    <button
                      className={outline}
                      disabled={busy}
                      onClick={() => confirm(w.instance)}
                    >
                      <RotateCw />
                      Restart
                    </button>
                  )}
                </div>
              </div>
            ),
          )}
          <div className="mt-5 flex justify-end gap-2">
            <button disabled={busy} onClick={close}>
              Cancel
            </button>
            <button
              className={primary}
              disabled={
                busy ||
                (!dirty && (!shared || !row.targets.length)) ||
                !Number.isInteger(seconds) ||
                seconds < 1 ||
                seconds > 86400 ||
                (shared && !!row.reason)
              }
              onClick={review}
            >
              {dirty || !shared ? "Review changes" : "Review deployments"}
            </button>
          </div>
        </>
      )}
    </Dialog>
  );
}
