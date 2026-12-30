import { HarnessLogos } from "../components/harnesses/HarnessLogo";
import { useState } from "react";
import { RotateCw } from "lucide-react";
import { useNow } from "../lib/now";
import { when } from "../lib/when";
import { short } from "../app/navigation";
import { alert, cn, line, outline } from "../components/ui";
import { memory, modes, uptime, type Instance } from "./model";

export function Processes({
  workers,
  home,
  busy,
  onRestart,
}: {
  workers: Instance[];
  home: string;
  busy: boolean;
  onRestart: (instance: string) => Promise<void>;
}) {
  const [restart, confirm] = useState<string>();
  const now = useNow();
  if (!workers.length) return null;
  return (
    <>
      <h3 className="mt-5 mb-2">Shared processes</h3>
      {workers.map((w) =>
        w.error ? (
          <p key={w.instance} className={alert}>
            {w.error}
            <small className="mt-1 block text-inherit first-letter:uppercase">
              {when(w.time, now)}
            </small>
          </p>
        ) : (
          <div key={w.instance} className="mb-3 grid gap-1">
            <div title={modes[w.mode]}>{short(w.cwd, home)}</div>
            <div className="text-xs text-muted tabular-nums">
              Process {w.pid}, {memory([w])}, running for {uptime(w.uptime)}
            </div>
            <div className={cn(line, "flex-wrap")}>
              {w.clients.length ? (
                <HarnessLogos names={w.clients} />
              ) : (
                "No clients"
              )}
              {restart === w.instance ? (
                <>
                  <button disabled={busy} onClick={() => confirm(undefined)}>
                    Cancel
                  </button>
                  <button
                    className={outline}
                    disabled={busy}
                    onClick={() =>
                      void onRestart(w.instance).then(() => confirm(undefined))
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
    </>
  );
}
