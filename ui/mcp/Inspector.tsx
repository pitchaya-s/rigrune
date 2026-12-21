import { useEffect, useState } from "react";
import { DetailPane } from "../library/DetailPane";
import { alert, change, cn, line, primary, tab } from "../components/ui";
import { call, checkSnapshot } from "../lib/hosts";
import type { Plan, Snapshot } from "../lib/types";
import {
  type Instance,
  type DashboardProps,
  type ServerRow,
  type Panel,
} from "./model";
import { Sharing } from "./Sharing";
import { Processes } from "./Processes";
import { Matches } from "./Matches";
import { Diagnostics } from "./Diagnostics";

export function Inspector({
  machine,
  snapshot,
  row,
  panel,
  setPanel,
  busy,
  workers,
  changed,
  setBusy,
  reload,
  close,
}: DashboardProps & {
  panel: Panel;
  setPanel: (panel: Panel) => void;
  row: ServerRow;
  workers: Instance[];
  reload: () => void;
  close: () => void;
}) {
  const [mode, setMode] = useState(row.mode);
  const [idle, setIdle] = useState(String(row.idle));
  const [plan, preview] = useState<Plan>();
  const [others, setOthers] = useState<string[]>([]);
  const hasEntries = Object.keys(row.members ?? {}).length > 0;
  const hasMatches = !!(row.matches?.length || row.conflicts?.length);
  // A shared server starts from one config that every entry connects to.
  const panels: Panel[] = [
    "Sharing",
    ...(hasMatches ? (["Matches"] as const) : []),
    ...(row.mode !== "dedicated" ? (["Config"] as const) : []),
    "Diagnostics",
    "File",
  ];
  const [error, problem] = useState("");
  useEffect(() => {
    preview(undefined);
    problem("");
  }, [panel]);
  const shared = mode !== "dedicated";
  const seconds = shared ? Number(idle) : row.idle;
  const dirty =
    mode !== row.mode || (shared && (seconds !== row.idle || row.changed));
  async function perform(action: () => Promise<void>) {
    setBusy(true);
    problem("");
    try {
      await action();
    } catch (e) {
      problem(String(e));
      preview(undefined);
    } finally {
      setBusy(false);
    }
  }
  function review() {
    const payload =
      panel === "Matches"
        ? {
            action: "mcpconsolidate",
            id: row.id,
            others,
            mode: row.mode === "dedicated" ? "project" : row.mode,
            idle: row.idle,
          }
        : { action: "mcpmode", id: row.id, mode, idle: seconds };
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
    <DetailPane
      label="MCP server details"
      title={plan ? "Review sharing" : row.name}
      path={plan ? undefined : row.path}
      home={snapshot.home}
      machine={machine}
      changed={changed}
      file={
        plan
          ? undefined
          : panel === "File"
            ? { ...row, kind: "MCP" }
            : panel === "Config" && row.mode !== "dedicated"
              ? { ...row, kind: "MCP", config: true }
              : undefined
      }
      busy={busy}
      setBusy={setBusy}
      close={close}
      className="@container/pane h-full"
      navigation={
        !plan && (
          <div
            className={cn(
              "flex items-center gap-4",
              hasMatches && "@max-[254px]/pane:-mx-1.5",
            )}
            role="group"
            aria-label="Server details"
          >
            {panels.map((name) => (
              <button
                key={name}
                className={cn(
                  tab,
                  "@max-[350px]/pane:px-0 @max-[350px]/pane:text-xs",
                )}
                aria-pressed={panel === name}
                disabled={busy}
                onClick={() => {
                  setPanel(name);
                  problem("");
                }}
              >
                {name}
              </button>
            ))}
          </div>
        )
      }
    >
      <div
        key={plan ? "review" : panel}
        className="min-h-0 flex-1 overflow-y-auto px-5 py-4 @max-[350px]/pane:px-3 wrap-anywhere [scrollbar-width:thin]"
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
                {msg.replaceAll(snapshot.home + "/", "~/")}
              </div>
            ))}
            {plan.blocked.map((msg, i) => (
              <div key={i} className={alert}>
                {msg.replaceAll(snapshot.home + "/", "~/")}
              </div>
            ))}
            <p className="my-4 text-muted">
              Reconnect your agents to use the new configuration. Existing
              sessions keep their current server.
            </p>
            <div className={cn(line, "flex-wrap")}>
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
            {panel === "Diagnostics" ? (
              <Diagnostics
                row={row}
                workers={workers}
                machine={machine}
                snapshot={snapshot}
                busy={busy}
                perform={perform}
              />
            ) : panel === "Matches" ? (
              <Matches
                row={row}
                snapshot={snapshot}
                others={others}
                setOthers={setOthers}
                busy={busy}
                review={review}
              />
            ) : (
              <>
                <Sharing
                  row={row}
                  home={snapshot.home}
                  mode={mode}
                  idle={idle}
                  setMode={setMode}
                  setIdle={setIdle}
                  busy={busy}
                />
                <Processes
                  workers={workers}
                  home={snapshot.home}
                  busy={busy}
                  onRestart={(instance) =>
                    perform(async () => {
                      await call(machine, { action: "mcprestart", instance });
                      reload();
                    })
                  }
                />
                <div className="mt-5 flex flex-wrap justify-end gap-2">
                  <button disabled={busy} onClick={close}>
                    Cancel
                  </button>
                  <button
                    className={primary}
                    disabled={
                      busy ||
                      (!dirty &&
                        (!shared || (!row.targets.length && !hasEntries))) ||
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
          </>
        )}
      </div>
    </DetailPane>
  );
}
