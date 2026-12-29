import { Prose } from "../components/Prose";
import { deleteItem, FileActions, fileMenu } from "../library/FileActions";
import { useEffect, useRef, useState } from "react";
import { ArrowLeft } from "lucide-react";
import { DetailPane } from "../library/DetailPane";
import { IconPicker } from "../library/IconPicker";
import { CopyToLibrary, LeadsTo } from "../library/Inspector";
import { ResourceHeading } from "../library/ResourceHeading";
import { place } from "../library/place";
import { alert, change, cn, line, outline, primary } from "../components/ui";
import { call, checkSnapshot } from "../lib/hosts";
import type { Plan, Snapshot } from "../lib/types";
import type { Instance, DashboardProps, ServerRow, Panel, Mode } from "./model";
import { Sharing } from "./Sharing";
import { Processes } from "./Processes";
import { Deployments } from "./Deployments";
import { Diagnostics } from "./Diagnostics";

export function Inspector({
  machine,
  update,
  deploy,
  remove,
  copying,
  snapshot,
  row,
  rows,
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
  rows: ServerRow[];
  workers: Instance[];
  reload: () => void;
  close: () => void;
}) {
  // A first match suggests project sharing until the user chooses a mode.
  const [choice, choose] = useState<Mode>();
  const [idle, setIdle] = useState(String(row.idle));
  const [plan, preview] = useState<Plan>();
  const linked = Object.keys(row.members ?? {}).filter((id) => id !== row.id);
  const [selection, setSelection] = useState<string[]>();
  const apart = row.apart ?? [];
  // Sharing for the first time takes in every entry that starts the same
  // server. After that, a match that was left out stays out.
  const joining =
    (choice ?? row.mode) !== "dedicated" &&
    !Object.keys(row.members ?? {}).length;
  const selected = selection ?? (joining ? (row.matches ?? []) : linked);
  const others = selected.filter((id) => !linked.includes(id));
  const [error, problem] = useState("");
  const matches = useRef<HTMLDivElement>(null);
  const consolidating = others.length > 0;
  const mode =
    choice ??
    (consolidating && row.mode === "dedicated" ? "project" : row.mode);
  const shared = mode !== "dedicated";
  const unlink = shared ? linked.filter((id) => !selected.includes(id)) : [];
  const changingLinks = consolidating || unlink.length > 0;
  const seconds = shared ? Number(idle) : row.idle;
  const dirty =
    changingLinks ||
    mode !== row.mode ||
    (shared && (seconds !== row.idle || row.changed || apart.length > 0));
  const hasEntries = Object.keys(row.members ?? {}).length > 0;
  const editing = panel === "File";
  const sharedConfig = row.mode !== "dedicated";
  const item = snapshot.inventory.items.find((i) => i.id === row.id);
  // Entries connected to a shared server are separated before it goes.
  const linkedEntry = Object.values(row.members ?? {}).some(
    (entry) => entry.standalone,
  );
  const erase =
    remove && item && !linked.length && !linkedEntry
      ? () => remove([row.id])
      : undefined;
  // Its own machine runs a remote server, so there's no process to share.
  const remote = !!row.address;

  useEffect(() => {
    preview(undefined);
    problem("");
    if (panel === "Matches") {
      matches.current?.scrollIntoView({ block: "nearest" });
      matches.current
        ?.querySelector<HTMLInputElement>("input[data-match]")
        ?.focus({ preventScroll: true });
      setPanel("Details");
    }
  }, [panel, setPanel]);

  function reset() {
    choose(undefined);
    setIdle(String(row.idle));
    setSelection(undefined);
    problem("");
  }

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
    const payload = {
      action: changingLinks ? "mcpconsolidate" : "mcpmode",
      id: row.id,
      mode,
      idle: seconds,
      ...(changingLinks && { others, unlink }),
    };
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
  const back = () => setPanel("Details");
  return (
    <DetailPane
      label="MCP server details"
      title={
        plan
          ? "Review sharing"
          : editing
            ? sharedConfig
              ? "Shared config of " + row.name
              : row.name
            : undefined
      }
      path={plan || sharedConfig ? undefined : row.path}
      home={snapshot.home}
      machine={machine}
      changed={changed}
      file={editing ? { ...row, kind: "MCP", config: sharedConfig } : undefined}
      busy={busy}
      setBusy={setBusy}
      close={close}
      className="@container/pane h-full"
      navigation={
        editing && (
          <button
            className="-ml-2 mb-2 text-sm text-muted"
            disabled={busy}
            onClick={back}
          >
            <ArrowLeft /> Back to details
          </button>
        )
      }
    >
      <div
        key={plan ? "review" : "details"}
        className={cn(
          "min-h-0 flex-1 overflow-y-auto px-5.5 pb-8 max-[1150px]:px-3.75 @max-[350px]/pane:px-3 wrap-anywhere [scrollbar-width:thin]",
          plan && "pt-4",
        )}
      >
        {plan ? (
          <div className="space-y-2">
            {plan.changes.map((msg, i) => (
              <div key={i} className={change}>
                <Prose>{msg.replaceAll(snapshot.home + "/", "~/")}</Prose>
              </div>
            ))}
            {plan.blocked.map((msg, i) => (
              <div key={i} className={alert}>
                <Prose>{msg.replaceAll(snapshot.home + "/", "~/")}</Prose>
              </div>
            ))}
            <p className="my-4 text-muted">
              Restart harness sessions to use the new configuration. Existing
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
            <ResourceHeading
              close={close}
              busy={busy}
              className="-mx-5.5 mb-4 px-5.5 max-[1150px]:-mx-3.75 max-[1150px]:px-3.75 @max-[350px]/pane:-mx-3 @max-[350px]/pane:px-3"
              name={row.name}
              kind={sharedConfig ? "Shared MCP server" : "MCP server"}
              menu={
                sharedConfig
                  ? erase && [deleteItem(erase)]
                  : fileMenu({
                      id: row.id,
                      path: row.path,
                      machine,
                      request: (payload) => call(machine, payload),
                      setProblem: problem,
                      remove: erase,
                    })
              }
            >
              {item && (
                <IconPicker
                  item={item}
                  catalog={snapshot.catalog}
                  update={update}
                  disabled={busy}
                />
              )}
            </ResourceHeading>
            <FileActions
              kind="MCP"
              busy={busy}
              inspect={() => setPanel("File")}
              deploy={item && (() => deploy(item.id))}
            />
            {!sharedConfig && (
              <>
                <h3>Location</h3>
                <span title={row.path}>
                  {place({ ...row, kind: "MCP" }, snapshot)}
                  {machine.alias && " on " + machine.alias}
                </span>
                <LeadsTo path={row.path} snapshot={snapshot} />
                {item && <CopyToLibrary item={item} copying={copying} />}
              </>
            )}
            {remote && (
              <>
                <h3>Address</h3>
                <code>{row.address}</code>
              </>
            )}
            {!!row.variables?.length && (
              <>
                <h3>Environment variables</h3>
                <code>{row.variables.join(", ")}</code>
              </>
            )}
            {remote ? (
              row.targets.length > 0 && (
                <h3 className="mt-5 mb-2">Deployments</h3>
              )
            ) : (
              <>
                <h3 className="mt-5 mb-2">Sharing</h3>
                <Sharing
                  row={row}
                  mode={mode}
                  idle={idle}
                  setMode={(next) => {
                    choose(next);
                    if (next === "dedicated") setSelection(undefined);
                  }}
                  setIdle={setIdle}
                  busy={busy}
                />
              </>
            )}
            <div ref={matches}>
              <Deployments
                row={remote ? { ...row, conflicts: [] } : row}
                rows={rows}
                snapshot={snapshot}
                selected={shared ? selected : []}
                busy={busy}
                setSelected={(ids) => {
                  if (ids.length && choice === "dedicated") choose(undefined);
                  setSelection(ids);
                }}
              />
            </div>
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
            {!remote && (
              <>
                <h3 className="mt-5 mb-2">Diagnostics</h3>
                <Diagnostics
                  key={row.id}
                  row={row}
                  workers={workers}
                  machine={machine}
                  snapshot={snapshot}
                  busy={busy}
                  perform={perform}
                />
              </>
            )}
          </>
        )}
      </div>
      {error && (
        <p
          className={cn(
            alert,
            "mx-3 mb-3 max-h-28 overflow-y-auto wrap-anywhere",
          )}
          role="alert"
        >
          <Prose>{error}</Prose>
        </p>
      )}
      {!plan &&
        (dirty || (shared && (row.targets.length > 0 || hasEntries))) && (
          <div className="flex shrink-0 flex-wrap items-center justify-end gap-2 border-t border-line px-5 py-3 @max-[350px]/pane:px-3">
            {dirty && (
              <button disabled={busy} onClick={reset}>
                Reset
              </button>
            )}
            <button
              className={dirty ? primary : outline}
              disabled={
                busy ||
                !Number.isInteger(seconds) ||
                seconds < 1 ||
                seconds > 86400 ||
                (shared && !!row.reason)
              }
              onClick={review}
            >
              {dirty ? "Review changes" : "Review connections"}
            </button>
          </div>
        )}
    </DetailPane>
  );
}
