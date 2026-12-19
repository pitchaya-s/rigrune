import { useState } from "react";
import { short } from "../app/navigation";
import { Dialog } from "../components/Dialog";
import { alert, change, cn, line, primary, tab, tabs } from "../components/ui";
import { call, checkSnapshot } from "../lib/hosts";
import type { Plan, Snapshot } from "../lib/types";
import { type Instance, type DashboardProps, type ServerRow } from "./model";
import { Sharing } from "./Sharing";
import { Processes } from "./Processes";
import { Matches } from "./Matches";
import { Diagnostics } from "./Diagnostics";

export function Inspector({
  machine,
  snapshot,
  row,
  showMatches,
  workers,
  changed,
  setBusy,
  reload,
  close,
}: DashboardProps & {
  showMatches: boolean;
  row: ServerRow;
  workers: Instance[];
  reload: () => void;
  close: () => void;
}) {
  const [mode, setMode] = useState(row.mode);
  const [idle, setIdle] = useState(String(row.idle));
  const [busy, working] = useState(false);
  const [plan, preview] = useState<Plan>();
  const [panel, setPanel] = useState(showMatches ? "Matches" : "Sharing");
  const [others, setOthers] = useState<string[]>([]);
  const hasEntries = Object.keys(row.members ?? {}).length > 0;
  const hasMatches = !!(row.matches?.length || row.conflicts?.length);
  const panels = hasMatches
    ? ["Sharing", "Matches", "Diagnostics"]
    : ["Sharing", "Diagnostics"];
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
    <Dialog
      title={plan ? "Review sharing" : row.name}
      busy={busy}
      close={close}
      className="w-[min(560px,94%)] text-sm wrap-anywhere"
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
          <div
            className={cn(tabs, "mb-4 min-h-0 gap-5")}
            role="group"
            aria-label="Server details"
          >
            {panels.map((name) => (
              <button
                key={name}
                className={tab}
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
              <div className="mt-5 flex justify-end gap-2">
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
    </Dialog>
  );
}
