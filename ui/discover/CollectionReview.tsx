import { SelectField } from "../components/FilterMenu";
import { CollectionField } from "../components/CollectionChoice";
import { useEffect, useRef, useState } from "react";
import { ArrowLeft, Check, Copy, Download } from "lucide-react";
import { inSentence, local, type Machine } from "../lib/hosts";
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
import { Abilities } from "./Abilities";
/** Where RigRune took something out of what someone shares. */
export type Secret = { path: string; line: number; what: string };
export type Hidden = { secrets: Secret[]; text: string; original: string };

export function CollectionReview({
  hidden,
  review,
  setReview,
  target,
  from,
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
  sharing,
}: {
  hidden?: Hidden;
  review: string;
  setReview: (s: string) => void;
  target: string;
  /** The machine it comes from. */
  from: string;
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
  sharing: boolean;
}) {
  const [plan, setPlan] = useState<Plan>();
  const [copied, setCopied] = useState("");
  const several = machines.length > 1;
  // Sending goes to another machine, once one is chosen.
  const chosen = !sharing || target !== from;
  const where = inSentence(target);
  const [request, setRequest] = useState<{ package: object }>();
  useEffect(() => {
    if (sharing) return;
    const timer = window.setTimeout(() => {
      try {
        setRequest({ package: JSON.parse(review) });
      } catch {
        // Not whole while someone edits it. Saving it says what is wrong.
      }
    }, 300);
    return () => window.clearTimeout(timer);
  }, [review, sharing]);
  const box = useRef<HTMLTextAreaElement>(null);
  async function copy() {
    try {
      await navigator.clipboard.writeText(review);
      setCopied(review);
    } catch {
      // Leave the text ready for Ctrl+C.
      box.current?.select();
    }
  }
  return (
    <>
      <button className={goBack} onClick={() => setReview("")}>
        <ArrowLeft />
        Back
      </button>
      <p>
        {sharing
          ? "Read this through and take out any passwords, keys and private addresses. Whoever gets it can paste it into Discover, under Import JSON."
          : "Read every file and server command before you save them. You can edit the text here."}
      </p>
      {hidden && review !== hidden.original && (
        <div role="status" className={cn(alert, "mb-3")}>
          <p className="mt-0 mb-1.5">
            RigRune took out what looks like{" "}
            {hidden.secrets.length === 1 ? "a secret" : "secrets"}. The text
            reads <code>[hidden]</code> there.
          </p>
          <ul className="m-0 max-h-32 list-none space-y-0.5 overflow-y-auto p-0">
            {hidden.secrets.map(({ path, line, what }) => (
              <li key={path + line} className="wrap-anywhere">
                <code>{path}</code>, line {line}: {what}
              </li>
            ))}
          </ul>
          {review === hidden.text && (
            <button
              className={cn(outline, "mt-2.5")}
              onClick={() => setReview(hidden.original)}
            >
              Put {hidden.secrets.length === 1 ? "it" : "them"} back
            </button>
          )}
        </div>
      )}
      <textarea
        spellCheck={false}
        ref={box}
        aria-label="Collection JSON"
        value={review}
        readOnly={!!plan}
        onChange={(e) => setReview(e.target.value)}
      />
      {request && <Abilities machine={local} request={request} />}
      {sharing && (
        <div className="mt-3 flex items-center justify-end">
          <button className={primary} onClick={() => void copy()}>
            {copied === review ? <Check /> : <Copy />}
            {copied === review ? "Copied" : "Copy"}
          </button>
        </div>
      )}
      {sharing && several && (
        <>
          <h3>Or send it to one of your machines</h3>
          {chosen && (
            <p>
              Merging reuses resources that are already there and adds the rest.
              Tags, collections and deployments on that machine stay as they
              are.
            </p>
          )}
        </>
      )}
      {(!sharing || several) && (
        <>
          <div className={cn(line, "mt-3")}>
            {several && (
              <label className="min-w-0 flex-1">
                Destination
                <SelectField
                  label="Destination"
                  className="mt-1.5"
                  value={target}
                  onChange={changeDestination}
                  options={machines.map(({ alias }) => ({
                    value: alias,
                    label:
                      sharing && alias === from
                        ? "Choose a machine"
                        : label(alias),
                  }))}
                  disabled={!!plan}
                />
              </label>
            )}
            <div className="flex-1 min-w-0 font-medium">
              {chosen && (
                <CollectionField
                  optional
                  catalog={destination.catalog}
                  disabled={!!prior || !!plan}
                  value={group}
                  choose={setGroup}
                />
              )}
            </div>
          </div>
          {chosen && destination.imports?.length > 0 && (
            <label>
              Existing import
              <SelectField
                label="Existing import"
                className="mt-1.5"
                disabled={!!plan}
                value={prior}
                onChange={setPrior}
                options={[
                  { value: "", label: "Add a separate revision" },
                  ...destination.imports.map((r) => ({
                    value: r.path,
                    label: `Update ${r.origin || r.path.slice(-10)}${r.group ? " in " + r.group : ""}`,
                  })),
                ]}
              />
            </label>
          )}
          {prior && (
            <p>
              Tags, collections and deployments stay as they are, and Deploy &
              sync offers each deployment the update. You can't update files
              that have been edited here. The old files stay on disk.
            </p>
          )}
          {plan ? (
            <>
              <h3>
                Merge into {group} on {where}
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
                <button className={outline} onClick={() => setPlan(undefined)}>
                  Back
                </button>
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
            chosen && (
              <div className={cn(line, "mt-4 justify-end")}>
                {!prior && group.trim() && (
                  <>
                    {!sharing && (
                      <small className="mr-auto">
                        Merging reuses resources you already have. A copy is
                        kept separately.
                      </small>
                    )}
                    <button
                      className={outline}
                      onClick={() => preview(setPlan)}
                    >
                      Review merge{several && " on " + where}
                    </button>
                  </>
                )}
                <button
                  className={sharing ? outline : primary}
                  onClick={() => apply()}
                >
                  <Download />
                  {prior ? "Update" : "Save copy"}
                  {several && (prior ? " on " : " to ") + where}
                </button>
              </div>
            )
          )}
        </>
      )}
    </>
  );
}
