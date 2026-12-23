import { CircleAlert } from "lucide-react";
import { short } from "../app/navigation";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import { alert, cn } from "../components/ui";
import type { Target } from "../lib/types";
import { Conflicts } from "./Conflicts";
import { problems, type Decisions, type Review } from "./reviews";

const actions: Record<string, [string, string]> = {
  Enable: ["Deploy", "text-green"],
  Disable: ["Remove", "text-danger"],
  Refresh: ["Update", "text-purple"],
  Skip: ["No changes", "text-muted"],
};

/** What a review found: open problems, choices to make and the changes. */
export function ReviewedPlan({
  review,
  choose,
  applied = false,
}: {
  review: Review;
  choose: (decisions: Decisions) => void;
  applied?: boolean;
}) {
  const { station, payload, plan } = review;
  const { home } = station.data;
  const n = plan.changes.length;
  return (
    <>
      {problems(review).map((text, i) => (
        <p key={i} role="alert" className={cn(alert, "my-2")}>
          {text
            .replaceAll(home + "/", "~/")
            .replaceAll(" · " + home, " · Home")}
        </p>
      ))}
      {!applied && <Conflicts review={review} choose={choose} />}
      {n > 0 && (
        <details className="mt-3" open={!applied}>
          <summary className="w-fit text-purple">
            {n} planned {n === 1 ? "change" : "changes"}
          </summary>
          <PlannedChanges
            changes={plan.changes}
            home={home}
            targets={
              payload.action === "batch"
                ? payload.rows.map((r) => r.target)
                : []
            }
          />
        </details>
      )}
    </>
  );
}

/** The review's lines, grouped under the destination they belong to. */
function PlannedChanges({
  changes,
  home,
  targets,
}: {
  changes: string[];
  home: string;
  targets: Target[];
}) {
  // Match the entire batch heading. Collection names and paths can also contain dots.
  const destinations = new Map(
    targets.map((target) => [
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
      {changes.map((message, i) => {
        const split = message.indexOf(" · ");
        const kind = split < 0 ? "" : message.slice(0, split);
        const detail = split < 0 ? message : message.slice(split + 3);
        const target = destinations.get(detail);
        if (target && actions[kind]) {
          const [action, tone] = actions[kind];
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
              <span className={cn("ml-auto text-xs font-semibold", tone)}>
                {action}
              </span>
            </li>
          );
        }
        // The source review reminder appears once above the plan.
        const text =
          kind === "MCP" || kind === "Hook"
            ? detail.replace(/\. Review the source before enabling$/, "")
            : detail;
        const warn = kind === "Left out";
        return (
          <li
            key={i}
            className={cn(
              "px-3 py-1.5",
              kind && "grid grid-cols-[min(28%,9rem)_minmax(0,1fr)] gap-x-3",
            )}
          >
            {kind && (
              <span
                className={cn(
                  "font-medium",
                  warn && "flex items-start gap-1.5 text-warn",
                )}
              >
                {warn && <CircleAlert className="mt-0.75 size-3.5" />}
                {kind}
              </span>
            )}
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
