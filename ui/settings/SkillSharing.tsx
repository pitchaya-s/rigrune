import { useState } from "react";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import { SwitchButton } from "../components/SwitchButton";
import { alert, change, cn, outline, primary } from "../components/ui";
import { call, checkSnapshot, type Machine } from "../lib/hosts";
import type { Plan, SkillSwitch, Snapshot } from "../lib/types";
import { useHarnesses } from "./preferences";

// What each switch does, in the words of the harness's own setting.
function describe(s: SkillSwitch) {
  if (!s.folders.length)
    return (
      "Hides skills RigRune deploys only to other harnesses, by name, in ~/" +
      s.file +
      ". Skills you add to .claude/skills yourself stay visible."
    );
  return (
    "Stops reading " +
    s.folders.join(" and ") +
    ", including skills you add there yourself. RigRune gives it its own copies. Set in ~/" +
    s.file +
    "."
  );
}

const cursor =
  "RigRune can't change this. In the Cursor app, turn off Settings → Rules, Skills, Subagents → Include third-party Plugins, Skills, and other configs. The Cursor CLI always reads them.";

/** Turns off each harness's reading of skills meant for other harnesses. */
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
  const [pending, setPending] = useState<{
    harness: string;
    on: boolean;
    plan: Plan;
  }>();
  const [error, setError] = useState("");
  const switches = snapshot.compat ?? [];
  const names = useHarnesses(snapshot.harnesses).visible.map((h) => h.name);
  async function run(harness: string, on: boolean, review?: string) {
    setBusy(true);
    setError("");
    try {
      const payload = { action: "compat", harness, on, review: review ?? null };
      if (review) {
        changed(checkSnapshot(await call<Snapshot>(machine, payload)));
        setPending(undefined);
      } else
        setPending({ harness, on, plan: await call<Plan>(machine, payload) });
    } catch (e) {
      setError(String(e));
      setPending(undefined);
    } finally {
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
          const review = pending?.harness === name ? pending : undefined;
          return (
            <li key={name} className="px-4 py-3">
              <div className="flex items-start gap-3">
                <HarnessLogo name={name} className="mt-0.5 size-5" />
                <div className="min-w-0 flex-1">
                  <b className="block">{name}</b>
                  <p className="m-0 text-sm text-muted">
                    {s ? describe(s) : cursor}
                  </p>
                  {!!s?.denied?.length && (
                    <p className="m-0 mt-1 text-sm">
                      Hiding {s.denied.join(", ")}
                    </p>
                  )}
                </div>
                {s && (
                  <SwitchButton
                    title={name + " · Keep skills separate"}
                    on={review ? review.on : s.on}
                    disabled={busy || (!!pending && !review)}
                    set={(on) =>
                      review ? setPending(undefined) : run(name, on)
                    }
                  />
                )}
              </div>
              {review && (
                <div
                  role="group"
                  aria-label={"Review " + name}
                  className={cn(change, "mt-3 ml-8")}
                >
                  <ul className="m-0 pl-4 text-sm">
                    {review.plan.changes.map((c) => (
                      <li key={c}>{c}</li>
                    ))}
                  </ul>
                  <div className="mt-2.5 flex gap-2">
                    <button
                      className={primary}
                      disabled={busy || !!review.plan.blocked.length}
                      onClick={() => run(name, review.on, review.plan.review)}
                    >
                      Apply
                    </button>
                    <button
                      className={outline}
                      disabled={busy}
                      onClick={() => setPending(undefined)}
                    >
                      Cancel
                    </button>
                  </div>
                </div>
              )}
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
