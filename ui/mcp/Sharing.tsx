import { short } from "../app/navigation";
import { alert, cn, line } from "../components/ui";
import { modes, type Mode, type ServerRow } from "./model";

const descriptions: Record<Mode, string> = {
  dedicated: "Each harness starts its own server.",
  project: "Share in a registered project, or by working directory elsewhere.",
  global: "Share across directories and run from your home folder.",
};

type Props = {
  row: ServerRow;
  home: string;
  mode: Mode;
  idle: string;
  busy: boolean;
  setMode: (mode: Mode) => void;
  setIdle: (idle: string) => void;
};

export function Sharing({
  row,
  home,
  mode,
  idle,
  busy,
  setMode,
  setIdle,
}: Props) {
  const entries = Object.entries(row.members ?? {});
  const shared = mode !== "dedicated";
  return (
    <>
      {row.program && (
        <p className="mt-2">
          Program <span className="ml-1 font-mono text-ink">{row.program}</span>
        </p>
      )}
      <h3 className="mt-5 mb-2">Deployment mode</h3>
      <div className="space-y-1.5" role="group" aria-label="Deployment mode">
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
            <span className="whitespace-normal">
              {modes[m]}
              <small className="mt-0.5 block font-normal text-muted">
                {descriptions[m]}
              </small>
            </span>
          </button>
        ))}
      </div>
      {row.reason && <p className="mt-3 text-muted">{row.reason}</p>}
      {row.changed && (
        <p className={alert}>
          The source's command changed. Review to use it in the shared config.
          The config's environment and folder stay as they are.
        </p>
      )}
      {shared && (
        <>
          <label className={cn(line, "my-3")}>
            Idle timeout in seconds
            <input
              className="w-28 @max-[320px]/pane:w-20"
              disabled={busy}
              type="number"
              min={1}
              max={86400}
              value={idle}
              onChange={(e) => setIdle(e.target.value)}
            />
          </label>
          <p className={alert}>
            Use only trusted, stateless tools. Clients share server state and
            any access the server has on this machine.
          </p>
        </>
      )}
      {!!entries.length && (
        <>
          <h3 className="mt-5 mb-1.5">Consolidated entries</h3>
          {entries.map(([id, m]) => (
            <div key={id} className="py-1">
              {m.name}{" "}
              <span className="text-muted">· {short(m.path, home)}</span>
            </div>
          ))}
          <p className="mt-2 text-muted">
            Choose Dedicated to separate all entries and restore their original
            commands.
          </p>
        </>
      )}
      {!!row.targets.length && (
        <h3 className="mt-5 mb-1.5">Managed deployments</h3>
      )}
      {row.targets.length ? (
        row.targets.map((t, i) => (
          <div className="py-1" key={i}>
            {t.harness} · {t.project ? short(t.project, home) : "Home"} ·{" "}
            {t.group}
          </div>
        ))
      ) : entries.length ? null : (
        <p className="mt-3 text-muted">
          Deploy this server through a collection to use the selected mode.
          Unmanaged entries stay dedicated.
        </p>
      )}
    </>
  );
}
