import { useState } from "react";
import { short } from "../app/navigation";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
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
function PlannedChanges({ station, payload, plan }: Review) {
  const { home } = station.data;
  // Match the entire batch heading. Collection names and paths can also contain dots.
  const destinations = new Map(
    payload.rows.map(({ target }) => [
      [target.group, target.harness, target.project ?? home].join(" · "),
      target,
    ]),
  );
  const compact = (text: string) => text.replaceAll(home + "/", "~/");
  return (
    <ul
      aria-label="Planned changes"
      className="mt-3 mb-0 min-w-0 list-none divide-y divide-line overflow-hidden rounded-lg border border-line p-0 text-sm leading-normal wrap-anywhere"
    >
      {plan.changes.map((message, i) => {
        const split = message.indexOf(" · ");
        const kind = split < 0 ? "" : message.slice(0, split);
        const detail = split < 0 ? message : message.slice(split + 3);
        const target = destinations.get(detail);
        if (target && ["Enable", "Disable", "Refresh", "Skip"].includes(kind)) {
          return (
            <li
              key={i}
              className="flex flex-wrap items-center gap-x-2.5 gap-y-1 bg-bg px-3 py-2.5"
            >
              <HarnessLogo name={target.harness} className="size-4.5" />
              <strong>{target.harness}</strong>
              <span>{target.group}</span>
              <span className="text-muted" title={target.project ?? undefined}>
                {target.project ? short(target.project, home) : "Home"}
              </span>
              <span
                className={cn(
                  "ml-auto text-xs font-semibold",
                  kind === "Enable"
                    ? "text-green"
                    : kind === "Disable"
                      ? "text-danger"
                      : "text-muted",
                )}
              >
                {kind}
              </span>
            </li>
          );
        }
        // The source review reminder appears once above the plan.
        const text =
          kind === "MCP" || kind === "Hook"
            ? detail.replace(/\. Review the source before enabling$/, "")
            : detail;
        return (
          <li
            key={i}
            className={cn(
              "px-3 py-1.5",
              kind && "grid grid-cols-[min(28%,9rem)_minmax(0,1fr)] gap-x-3",
            )}
          >
            {kind && <span className="font-[570]">{kind}</span>}
            <span
              className="text-muted"
              title={text.includes(home + "/") ? text : undefined}
            >
              {compact(text)}
            </span>
          </li>
        );
      })}
    </ul>
  );
}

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
        Review hook scripts and MCP sources before applying. Each machine
        applies its changes independently.
      </p>
      {plans.map(({ station, plan, payload }) => (
        <section className={card} key={hostKey(station.machine)}>
          <label className="mt-0.5 mb-2.5 flex! items-center gap-2.5 font-semibold">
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
            <span>{label(station.machine)}</span>
            <span className="ml-auto text-sm font-normal text-muted">
              {payload.rows.length}{" "}
              {payload.rows.length === 1 ? "destination" : "destinations"}
            </span>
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
            <PlannedChanges station={station} payload={payload} plan={plan} />
          </details>
        </section>
      ))}
      <div
        className={cn(
          buttons,
          "sticky -bottom-10 z-1 mt-4.5 -mb-10 border-t border-line bg-surface py-3",
        )}
      >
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
