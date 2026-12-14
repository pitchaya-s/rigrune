import { useState } from "react";
import { ArrowLeft, Download } from "lucide-react";
import type { Machine } from "../lib/hosts";
import type { Plan, Snapshot } from "../lib/types";
import {
  alert,
  cn,
  goBack,
  line,
  members,
  outline,
  primary,
} from "../components/ui";
export function CollectionReview({
  review,
  setReview,
  target,
  machines,
  changeDestination,
  group,
  setGroup,
  destination,
  prior,
  setPrior,
  apply,
  label,
  preview,
}: {
  review: string;
  setReview: (s: string) => void;
  target: string;
  machines: Machine[];
  changeDestination: (alias: string) => void;
  group: string;
  setGroup: (s: string) => void;
  destination: Snapshot;
  prior: string;
  setPrior: (s: string) => void;
  apply: (reviewId?: string) => void;
  label: (alias: string) => string;
  preview: (save: (plan: Plan) => void) => void;
}) {
  const [plan, setPlan] = useState<Plan>();
  return (
    <>
      <button className={goBack} onClick={() => setReview("")}>
        <ArrowLeft />
        Back
      </button>
      <p>
        Review every file and server argument. Remove secrets before sharing.
        Merging reuses matching resources and adds missing ones. It keeps local
        tags, memberships and assignments.
      </p>
      <textarea
        spellCheck={false}
        aria-label="Collection JSON"
        value={review}
        readOnly={!!plan}
        onChange={(e) => setReview(e.target.value)}
      />
      <div className={line}>
        <label className="flex-1">
          Destination
          <select
            value={target}
            disabled={!!plan}
            onChange={(e) => changeDestination(e.target.value)}
          >
            {machines.map((m) => (
              <option key={m.alias} value={m.alias}>
                {label(m.alias)}
              </option>
            ))}
          </select>
        </label>
        <label className="flex-1">
          Collection
          <input
            className="mt-1.5"
            list="collections"
            disabled={!!prior || !!plan}
            value={group}
            onChange={(e) => setGroup(e.target.value)}
          />
        </label>
        <datalist id="collections">
          {destination.catalog.groups.map((g) => (
            <option key={g}>{g}</option>
          ))}
        </datalist>
      </div>
      {destination.imports?.length > 0 && (
        <label>
          Existing import
          <select
            disabled={!!plan}
            value={prior}
            onChange={(e) => setPrior(e.target.value)}
          >
            <option value="">Add a separate revision</option>
            {destination.imports.map((r) => (
              <option value={r.path} key={r.path}>
                Update {r.group} · {r.origin || r.path.slice(-10)}
              </option>
            ))}
          </select>
        </label>
      )}
      {prior && (
        <p>
          Preserve collection memberships and tags. Changed local files and
          active assignments block replacement. The old files stay on disk.
        </p>
      )}
      {plan ? (
        <>
          <h3>
            Merge into {group} on {label(target)}
          </h3>
          {plan.blocked.map((msg, i) => (
            <p key={i} className={alert}>
              {msg}
            </p>
          ))}
          <div className={members}>
            {plan.changes.map((msg, i) => (
              <p key={i} className="mx-2.75 my-1">
                {msg}
              </p>
            ))}
          </div>
          <div className={line}>
            <button onClick={() => setPlan(undefined)}>Edit transfer</button>
            <button
              className={primary}
              disabled={!!plan.blocked.length}
              onClick={() => apply(plan.review)}
            >
              Merge collection
            </button>
          </div>
        </>
      ) : (
        <div className={line}>
          {!prior && (
            <button
              className={cn(outline, "m-0")}
              disabled={!group.trim()}
              onClick={() => preview(setPlan)}
            >
              Review merge on {label(target)}
            </button>
          )}
          <button
            className={primary}
            disabled={!group.trim()}
            onClick={() => apply()}
          >
            <Download /> {prior ? "Update on" : "Save copy to"} {label(target)}
          </button>
        </div>
      )}
    </>
  );
}
