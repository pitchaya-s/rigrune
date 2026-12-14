import { useState } from "react";
import { call, checkSnapshot } from "../lib/hosts";
import { label, hostKey, type Station, type Choice } from "./stations";
import type { Plan, Snapshot } from "../lib/types";
import { alert, change, cn, outline, primary } from "../components/ui";
import { buttons, card, lead } from "./styles";

export type Review = {
  station: Station;
  payload: { action: "batch"; rows: Choice[]; version: number };
  plan: Plan;
};
export function DeploymentReview({
  plans,
  back,
  setBusy,
  changed,
}: {
  plans: Review[];
  back: () => void;
  setBusy: (v: boolean) => void;
  changed: (s: Station) => void;
}) {
  const [states, setStates] = useState<Record<string, string>>({});
  const [selected, setSelected] = useState(
    plans
      .filter((r) => !r.plan.blocked.length)
      .map((r) => hostKey(r.station.machine)),
  );
  const started = Object.keys(states).length > 0;
  const status = (id: string, message: string) =>
    setStates((prev) => ({ ...prev, [id]: message }));
  async function commit() {
    setBusy(true);
    try {
      await Promise.all(
        plans.map(async ({ station: { machine }, plan, payload }) => {
          const id = hostKey(machine);
          if (!selected.includes(id)) {
            status(id, "Skipped");
            return;
          }
          try {
            status(id, "Applying…");
            const data = checkSnapshot(
              await call<Snapshot>(machine, {
                ...payload,
                review: plan.review,
              }),
            );
            changed({ machine, data });
            status(id, "Applied");
          } catch (error) {
            status(id, "Unconfirmed · " + String(error));
          }
        }),
      );
    } finally {
      setBusy(false);
    }
  }
  return (
    <>
      <h2>Review deployments</h2>
      <p className={lead}>
        Each selected machine applies its changes together. A failure on one
        machine does not roll back the others. Review scripts and MCP commands
        before applying.
      </p>
      {plans.map(({ station, plan, payload }) => (
        <section className={card} key={hostKey(station.machine)}>
          <label className="mt-0.5 mb-2.5 flex items-center gap-2.25 font-semibold [&_input]:mr-2">
            <input
              type="checkbox"
              disabled={started || !!plan.blocked.length}
              checked={selected.includes(hostKey(station.machine))}
              onChange={(e) =>
                setSelected(
                  e.target.checked
                    ? [...selected, hostKey(station.machine)]
                    : selected.filter((id) => id !== hostKey(station.machine)),
                )
              }
            />
            {label(station.machine)} · {payload.rows.length}{" "}
            {payload.rows.length === 1 ? "destination" : "destinations"}
          </label>
          {states[hostKey(station.machine)] && (
            <p
              role="status"
              className={cn(
                states[hostKey(station.machine)] === "Applied"
                  ? cn(change, "bg-mint text-green")
                  : states[hostKey(station.machine)].startsWith("Unconfirmed")
                    ? alert
                    : change,
                "my-2",
              )}
            >
              {states[hostKey(station.machine)]}
            </p>
          )}
          {plan.blocked.map((m, i) => (
            <p key={i} className={cn(alert, "my-2")}>
              {m}
            </p>
          ))}
          <details className="mt-2.5" open={!started}>
            <summary className="text-purple">
              {plan.changes.length}{" "}
              {plan.changes.length === 1 ? "planned change" : "planned changes"}
            </summary>
            <ul className="mt-1 mb-0 list-none py-0 pr-0 pl-1 text-sm leading-normal wrap-anywhere text-muted">
              {plan.changes.map((m, i) => (
                <li
                  key={i}
                  className="relative py-1.25 pr-0 pl-3.5 before:absolute before:top-3.25 before:left-0.5 before:size-1 before:rounded-full before:bg-current before:opacity-60"
                >
                  {m}
                </li>
              ))}
            </ul>
          </details>
        </section>
      ))}
      <div className={cn(buttons, "mt-4.5")}>
        <button className={cn(outline, "shrink-0")} onClick={back}>
          {started ? "View results" : "Back to selection"}
        </button>
        {!started && (
          <button
            className={cn(primary, "shrink-0")}
            onClick={commit}
            disabled={!selected.length}
          >
            Apply to {selected.length}{" "}
            {selected.length === 1 ? "machine" : "machines"}
          </button>
        )}
      </div>
    </>
  );
}
