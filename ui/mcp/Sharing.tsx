import { Prose } from "../components/Prose";
import { alert, cn, line, seg, segButton } from "../components/ui";
import { modes, type Mode, type ServerRow } from "./model";

const labels: Record<Mode, string> = {
  dedicated: "Dedicated",
  project: "Per project",
  global: "Global",
};

type Props = {
  row: ServerRow;
  mode: Mode;
  idle: string;
  busy: boolean;
  setMode: (mode: Mode) => void;
  setIdle: (idle: string) => void;
};

export function Sharing({ row, mode, idle, busy, setMode, setIdle }: Props) {
  const shared = mode !== "dedicated";
  return (
    <>
      <div
        className={cn(seg, "@max-[280px]/pane:flex-col")}
        role="group"
        aria-label="Deployment mode"
      >
        {(Object.keys(modes) as Mode[]).map((m) => (
          <button
            key={m}
            title={modes[m]}
            aria-label={modes[m]}
            className={cn(
              segButton,
              "flex-1 px-1 @max-[280px]/pane:w-full @max-[280px]/pane:flex-auto",
            )}
            aria-pressed={mode === m}
            disabled={busy || (m !== "dedicated" && !!row.reason)}
            onClick={() => setMode(m)}
          >
            {labels[m]}
          </button>
        ))}
      </div>
      {row.reason && (
        <p className="mt-3 text-muted">
          <Prose>{row.reason}</Prose>
        </p>
      )}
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
          <p className="text-xs text-muted">
            Harnesses connect to one process and share its state and access.
          </p>
        </>
      )}
    </>
  );
}
