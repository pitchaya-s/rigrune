import { useState } from "react";
import { call, checkSnapshot } from "../lib/hosts";
import type { Snapshot } from "../lib/types";
import { alert, change, cn, outline, primary } from "../components/ui";
import { ReviewedPlan } from "./PlannedChanges";
import { ready, undecided, useAnswers, type Review } from "./reviews";
import { hostKey, label, type Station } from "./stations";
import { buttons, card, lead } from "./styles";

const idOf = (review: Review) => hostKey(review.station.machine);
/** Whether a plan adds something that runs code. */
export const runsCode = ({ plan }: Review) =>
  plan.changes.some((line) => /^(Hook|MCP|Shared MCP) · /.test(line));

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
  const [reviews, setReviews] = useState(plans);
  const [skipped, setSkipped] = useState<string[]>([]);
  const [states, setStates] = useState<Record<string, string>>({});
  const { choose, checking } = useAnswers((next) =>
    setReviews((prev) =>
      prev.map((r) => (r.station === next.station ? next : r)),
    ),
  );
  const several = reviews.length > 1;
  const started = Object.keys(states).length > 0;
  const included = reviews.filter((r) => !skipped.includes(idOf(r)));
  // One blocked machine doesn't hold back the others.
  const going = included.filter(ready);
  const open = included.reduce((n, r) => n + undecided(r), 0);
  const status = (id: string, message: string) =>
    setStates((prev) => ({ ...prev, [id]: message }));
  async function commit() {
    setBusy(true);
    try {
      await Promise.all(
        reviews.map(async (review) => {
          const id = idOf(review);
          const { machine } = review.station;
          if (!going.includes(review)) return status(id, "Skipped");
          try {
            status(id, "Applying…");
            const data = checkSnapshot(
              await call<Snapshot>(machine, {
                ...review.payload,
                review: review.plan.review,
              }),
            );
            changed({ machine, data });
            status(id, "Applied");
          } catch (error) {
            status(id, "Unconfirmed. " + String(error));
          }
        }),
      );
    } finally {
      setBusy(false);
    }
  }
  const notes = [
    reviews.some(runsCode) &&
      "Hooks and MCP servers can run code, so read their sources before you apply.",
    several && "Each machine applies its changes on its own.",
  ].filter(Boolean);
  return (
    <>
      <h2>Review changes</h2>
      {!started && notes.length > 0 && (
        <p className={lead}>{notes.join(" ")}</p>
      )}
      {reviews.map((review) => {
        const id = idOf(review);
        const state = states[id];
        const name = label(review.station.machine);
        const n =
          review.payload.action === "batch" ? review.payload.rows.length : 1;
        return (
          <section className={card} key={id} aria-label={name}>
            <div className="mt-0.5 mb-2.5 flex items-center gap-2.5 font-semibold">
              {several ? (
                <label className="m-0! flex! items-center gap-2.5 font-semibold!">
                  <input
                    type="checkbox"
                    disabled={started || review.plan.blocked.length > 0}
                    checked={going.includes(review)}
                    onChange={() =>
                      setSkipped(
                        skipped.includes(id)
                          ? skipped.filter((other) => other !== id)
                          : [...skipped, id],
                      )
                    }
                  />
                  {name}
                </label>
              ) : (
                name
              )}
              <span className="ml-auto text-sm font-normal text-muted">
                {n} {n === 1 ? "destination" : "destinations"}
              </span>
            </div>
            {state && (
              <p
                role="status"
                className={cn(
                  state.startsWith("Unconfirmed") ? alert : change,
                  state === "Applied" && "bg-mint text-green",
                  "my-2",
                )}
              >
                {state}
              </p>
            )}
            <ReviewedPlan
              review={review}
              choose={(decisions) => choose(review, decisions)}
              applied={started}
            />
          </section>
        );
      })}
      <div
        className={cn(
          buttons,
          "sticky -bottom-10 z-1 mt-4.5 -mb-10 border-t border-line bg-surface py-3",
        )}
      >
        <button className={cn(outline, "shrink-0")} onClick={back}>
          {started ? "Done" : "Back to selection"}
        </button>
        {!started && (
          <div className="flex min-w-0 flex-wrap items-center justify-end gap-3">
            {(open > 0 || checking) && (
              <span role="status" className="text-sm text-muted">
                {open > 0
                  ? open === 1
                    ? "1 choice left to make"
                    : open + " choices left to make"
                  : "Checking your choices…"}
              </span>
            )}
            <button
              className={cn(primary, "shrink-0")}
              onClick={commit}
              disabled={!going.length || checking || (open > 0 && !several)}
            >
              {several
                ? "Apply to " +
                  going.length +
                  (going.length === 1 ? " machine" : " machines")
                : "Apply changes"}
            </button>
          </div>
        )}
      </div>
    </>
  );
}
