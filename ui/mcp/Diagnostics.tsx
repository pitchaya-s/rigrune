import { useEffect, useState } from "react";
import { CheckCircle2 } from "lucide-react";
import { short } from "../app/navigation";
import { SelectField } from "../components/FilterMenu";
import { alert, cn, line, outline, primary } from "../components/ui";
import { tokenCount } from "../library/activity";
import { call } from "../lib/hosts";
import type { DashboardProps, Instance, ServerRow } from "./model";

type Check =
  { reason: string } | { review: string; executable: string; cwd: string };
type Result = {
  tools: string[];
  /** Estimated size of the tool definitions. */
  tokens?: number;
  protocol: string;
  elapsedMs: number;
};
type Props = Pick<DashboardProps, "snapshot" | "machine"> & {
  row: ServerRow;
  workers: Instance[];
  busy: boolean;
  perform: (action: () => Promise<void>) => Promise<void>;
};

function explain(row: ServerRow, workers: Instance[]) {
  const running = workers.filter((w) => w.pid);
  if (row.mode === "dedicated") return null;
  if (
    !row.targets.length &&
    !Object.values(row.members ?? {}).some((entry) => entry.standalone)
  )
    return "No active deployments.";
  if (!running.length)
    return "No shared process is running. Reconnect an agent to start one.";
  if (new Set(running.map((w) => w.cwd)).size > 1)
    return "Agents are using different working directories. Each directory gets its own process.";
  if (running.length > 1)
    return "Check that agents use the same PATH, environment and deployment version.";
  if (!running[0].clients.length)
    return "The process is idle. Reconnect an agent before the idle timeout.";
  if (running[0].clients.length === 1)
    return "Only one shared process is running. Connect another agent with the same working directory and environment.";
  return running[0].clients.length + " clients share one process.";
}

export function Diagnostics({
  row,
  workers,
  machine,
  snapshot,
  busy,
  perform,
}: Props) {
  const [project, setProject] = useState("");
  const [check, setCheck] = useState<Check>();
  const [result, setResult] = useState<Result>();
  const { home, catalog } = snapshot;
  const id = row.id;
  useEffect(() => {
    let active = true;
    setCheck(undefined);
    setResult(undefined);
    call<Check>(machine, { action: "mcpdoctor", id, project: project || null })
      .then((value) => {
        if (active) setCheck(value);
      })
      .catch((error) => {
        if (active) setCheck({ reason: String(error) });
      });
    return () => {
      active = false;
    };
  }, [machine, id, project]);

  function test(review: string) {
    setResult(undefined);
    void perform(async () => {
      setResult(
        await call<Result>(machine, {
          action: "mcpdoctor",
          id,
          project: project || null,
          test: review,
        }),
      );
    });
  }
  const status = explain(row, workers);
  return (
    <>
      {status && <p>{status}</p>}
      <dl className="mt-2 mb-4 grid grid-cols-[auto_1fr] items-center gap-x-5 gap-y-3 @max-[320px]/pane:grid-cols-1 @max-[320px]/pane:gap-y-1 border-y border-line py-4 [&_dt]:text-muted [&_dd]:ml-0 @max-[320px]/pane:[&_dt:not(:first-child)]:mt-2">
        <dt>Executable</dt>
        <dd className="font-mono text-xs">
          {check && "executable" in check
            ? short(check.executable, home)
            : (row.program ?? "—")}
        </dd>
        <dt>Working directory</dt>
        <dd className="min-w-0">
          {catalog.projects.length > 0 && row.mode !== "global" ? (
            <SelectField
              label="Working directory"
              value={project}
              disabled={busy}
              options={[
                { label: "Home", value: "" },
                ...catalog.projects.map((value) => ({
                  value,
                  label: short(value, home),
                })),
              ]}
              onChange={setProject}
            />
          ) : (
            "Home"
          )}
        </dd>
      </dl>
      {!check ? (
        <p role="status">Checking executable…</p>
      ) : "reason" in check ? (
        <p role="alert" className={alert}>
          {check.reason}
        </p>
      ) : machine.alias ? (
        <p>Run the connection test on the destination machine.</p>
      ) : (
        <>
          {result ? (
            <div role="status">
              <div className={cn(line, "flex-wrap")}>
                <strong className="flex items-center gap-2">
                  <CheckCircle2 className="text-green" />
                  Connected in {result.elapsedMs} ms
                </strong>
                <span className="text-xs text-muted">
                  MCP {result.protocol}
                </span>
              </div>
              <h3 className="mt-4 mb-1">
                Available tools ({result.tools.length})
              </h3>
              {!!result.tokens && (
                <p className="mt-0 mb-2 text-xs text-muted">
                  Their definitions are about {tokenCount(result.tokens)}{" "}
                  tokens. Some harnesses load them only when needed.
                </p>
              )}
              <ul className="my-0 max-h-52 list-none divide-y divide-line overflow-y-auto pl-0 font-mono text-xs">
                {result.tools.map((name, i) => (
                  <li className="py-2" key={i}>
                    {name}
                  </li>
                ))}
              </ul>
            </div>
          ) : (
            <p className="text-muted">
              Check the command and arguments in the source file first. This
              test starts a temporary server with your file access and lists its
              tools without calling them.
            </p>
          )}
          <div className="mt-5 flex justify-end">
            <button
              className={result ? outline : primary}
              disabled={busy}
              onClick={() => test(check.review)}
            >
              {busy ? "Testing…" : result ? "Test again" : "Test connection"}
            </button>
          </div>
        </>
      )}
    </>
  );
}
