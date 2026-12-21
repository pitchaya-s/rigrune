import { useState } from "react";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import { SwitchButton } from "../components/SwitchButton";
import { alert, cn } from "../components/ui";
import { call, checkSnapshot, type Machine } from "../lib/hosts";
import type { SkillSwitch, Snapshot } from "../lib/types";
import { useHarnesses } from "./preferences";

// What each switch does, without the settings files behind it.
function describe(s: SkillSwitch) {
  if (!s.folders.length)
    return "Hides skills RigRune deploys only to other harnesses. Skills you add to .claude/skills yourself stay visible.";
  return (
    "Stops reading " +
    s.folders.join(" and ") +
    " once RigRune deploys skills there, including skills you add there yourself. RigRune gives it its own copies."
  );
}

const cursor =
  "RigRune can't change this. In the Cursor app, turn off Settings → Rules, Skills, Subagents → Include third-party Plugins, Skills, and other configs. The Cursor CLI always reads them.";

/**
 * Keeps each harness to the skills deployed to it. Every switch starts on
 * and applies with deployments. Flipping one applies at once.
 */
export function SkillSharing({
  machine,
  snapshot,
  busy,
  setBusy,
  changed,
}: {
  machine: Machine;
  snapshot: Snapshot;
  busy: boolean;
  setBusy: (v: boolean) => void;
  changed: (snapshot: Snapshot) => void;
}) {
  const [working, setWorking] = useState<{ harness: string; on: boolean }>();
  const [error, setError] = useState("");
  const switches = snapshot.compat ?? [];
  const names = useHarnesses(snapshot.harnesses).visible.map((h) => h.name);
  async function flip(harness: string, on: boolean) {
    setBusy(true);
    setWorking({ harness, on });
    setError("");
    try {
      const payload = { action: "compat", harness, on, now: true };
      changed(checkSnapshot(await call<Snapshot>(machine, payload)));
    } catch (e) {
      setError(String(e));
    } finally {
      setWorking(undefined);
      setBusy(false);
    }
  }
  const rows = names.filter(
    (n) => n === "Cursor" || switches.some((s) => s.harness === n),
  );
  if (!switches.length)
    return <p>Update RigRune on this machine to change skill sharing.</p>;
  return (
    <>
      {error && (
        <p role="alert" className={cn(alert, "mb-3")}>
          {error}
        </p>
      )}
      <ul className="m-0 list-none divide-y divide-line rounded-xl border border-line p-0">
        {rows.map((name) => {
          const s = switches.find((s) => s.harness === name);
          return (
            <li key={name} className="px-4 py-3">
              <div className="flex items-start gap-3">
                <HarnessLogo name={name} className="mt-0.5 size-5" />
                <div className="min-w-0 flex-1">
                  <b className="block">{name}</b>
                  <p className="m-0 text-sm text-muted">
                    {s ? describe(s) : cursor}
                  </p>
                  {s?.waiting && (
                    <p className="m-0 mt-1 text-sm">
                      Applies with your next deployment.
                    </p>
                  )}
                  {!!s?.denied?.length && (
                    <p className="m-0 mt-1 text-sm">
                      Hiding {s.denied.join(", ")}
                    </p>
                  )}
                </div>
                {s && (
                  <SwitchButton
                    title={name + " · Keep skills separate"}
                    on={working?.harness === name ? working.on : s.on}
                    disabled={busy}
                    set={(on) => flip(name, on)}
                  />
                )}
              </div>
            </li>
          );
        })}
      </ul>
      <p className="mt-3 mb-0 text-sm text-muted">
        Changes appear in History and can be restored there. Start a new session
        in each harness to see them.
      </p>
    </>
  );
}
