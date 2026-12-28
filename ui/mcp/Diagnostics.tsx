import { Prose } from "../components/Prose";
import { useEffect, useState } from "react";
import { CheckCircle2 } from "lucide-react";
import { short } from "../app/navigation";
import { SelectField } from "../components/FilterMenu";
import { alert, cn, line, outline } from "../components/ui";
import { tokenCount } from "../library/activity";
import { call } from "../lib/hosts";
import type { DashboardProps, Instance, ServerRow } from "./model";

type Check =
  | { reason: string }
  | {
      review: string;
      command?: string;
      executable: string;
      cwd: string;
    };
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
    return "No harness uses this server yet.";
  if (!running.length)
    return "No shared process is running. Restart a harness session to start one.";
  if (new Set(running.map((w) => w.cwd)).size > 1)
    return "Harnesses are using different working directories. Each directory gets its own process.";
  if (running.length > 1)
    return "Several processes are running in one directory. Restart harness sessions that started before the last change. Harnesses with another PATH get their own process if it finds another copy of the program.";
  if (!running[0].clients.length)
    return "No harness is connected. The process stops after the idle timeout.";
  if (running[0].clients.length === 1) return "1 client is connected.";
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
  const { home, catalog } = snapshot;
  // A harness starts a project's server in that project.
  const [chosen, setProject] = useState(
    () =>
      catalog.projects
        .filter((p) => row.path.startsWith(p + "/"))
        .sort((a, b) => b.length - a.length)[0] ?? "",
  );
  const project = row.mode === "global" ? "" : chosen;
  const [check, setCheck] = useState<Check>();
  const [result, setResult] = useState<Result>();
  const [failure, setFailure] = useState("");
  const id = row.id;
  useEffect(() => {
    let active = true;
    setCheck(undefined);
    setResult(undefined);
    setFailure("");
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
    setFailure("");
    void perform(() =>
      call<Result>(machine, {
        action: "mcpdoctor",
        id,
        project: project || null,
        test: review,
      }).then(setResult, (error) => setFailure(String(error))),
    );
  }
  // The server's own words follow a blank line.
  const [reason, ...output] = failure.replace(/^(Error: )+/, "").split("\n\n");
  const status = explain(row, workers);
  const ready = check && "review" in check ? check : undefined;
  // An older version on another machine doesn't send the whole command.
  const command = ready?.command ?? row.program;
  return (
    <>
      {status && <p>{status}</p>}
      <dl className="mt-2 mb-4 grid grid-cols-[auto_1fr] items-center gap-x-5 gap-y-3 @max-[320px]/pane:grid-cols-1 @max-[320px]/pane:gap-y-1 border-y border-line py-4 [&_dt]:text-muted [&_dd]:ml-0 @max-[320px]/pane:[&_dt:not(:first-child)]:mt-2">
        {command && (
          <>
            <dt>Command</dt>
            <dd
              className="font-mono text-xs wrap-anywhere"
              title={ready?.executable}
            >
              {command}
            </dd>
          </>
        )}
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
          <Prose>{check.reason}</Prose>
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
            <>
              {reason && (
                <div role="alert" className={cn(alert, "mb-3")}>
                  <Prose>{reason}</Prose>
                </div>
              )}
              {output.length > 0 && (
                <>
                  <h3 className="mt-0 mb-1.5">What the server wrote</h3>
                  <pre
                    tabIndex={0}
                    aria-label="What the server wrote"
                    className="mt-0 mb-3 max-h-64 overflow-auto rounded-lg bg-bg px-3.25 py-2.5 font-mono text-xs leading-relaxed whitespace-pre-wrap wrap-anywhere"
                  >
                    {output.join("\n\n")}
                  </pre>
                </>
              )}
              <p className="text-muted">
                The test runs this server with your access to files and lists
                its tools without calling them. Read its command first.
              </p>
            </>
          )}
          <div className="mt-5 flex justify-end">
            <button
              className={outline}
              disabled={busy}
              onClick={() => test(check.review)}
            >
              {busy
                ? "Testing…"
                : result || failure
                  ? "Test again"
                  : "Test connection"}
            </button>
          </div>
        </>
      )}
    </>
  );
}
