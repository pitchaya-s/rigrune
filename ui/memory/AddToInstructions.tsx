import { useState } from "react";
import { short } from "../app/navigation";
import { Dialog, DialogActions } from "../components/Dialog";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import { Prose } from "../components/Prose";
import {
  alert,
  cn,
  member,
  members,
  outline,
  primary,
  seg,
  segButton,
} from "../components/ui";
import { ReviewedPlan } from "../deploy/PlannedChanges";
import { ready, startReview, type Review } from "../deploy/reviews";
import type { Station } from "../deploy/stations";
import { call, checkSnapshot } from "../lib/hosts";
import type { Snapshot } from "../lib/types";
import { promote, type Host, type Row } from "./notes";

/** Puts a note into the instruction files that harnesses read every time. */
export function AddToInstructions({
  row: { note, folder },
  hosts,
  station,
  done,
  close,
}: {
  row: Row;
  /** The harnesses in use that are set up here. */
  hosts: Host[];
  station: Station;
  done: (snapshot: Snapshot, review: string) => void;
  close: () => void;
}) {
  const [text, setText] = useState(note.instruction);
  const [project, setProject] = useState(false);
  const [remove, setRemove] = useState(false);
  const [off, setOff] = useState<string[]>([]);
  const [review, setReview] = useState<Review>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  // In a project, every harness has a file to read.
  const able = (host: Host) => project || !!host.file;
  const chosen = hosts.filter((h) => able(h) && !off.includes(h.harness));
  const { home } = station.data;

  async function run(work: () => Promise<void>) {
    setBusy(true);
    setError("");
    try {
      await work();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }
  const check = () =>
    run(async () => {
      const harnesses = chosen.map((h) => h.harness);
      const wanted = { file: note.file, text, harnesses, project, remove };
      setReview(await startReview(station, promote(wanted)));
    });
  const apply = ({ payload, plan }: Review) =>
    run(async () => {
      const wanted = { ...payload, review: plan.review };
      const data = await call<Snapshot>(station.machine, wanted);
      done(checkSnapshot(data), plan.review);
    });
  const problem = error && (
    <p role="alert" className={cn(alert, "mt-3 mb-0 text-sm wrap-anywhere")}>
      <Prose>{error}</Prose>
    </p>
  );
  return (
    <Dialog
      title="Add to instructions"
      close={close}
      busy={busy}
      className="w-[600px]"
    >
      {review ? (
        <>
          <ReviewedPlan review={review} choose={() => {}} />
          {problem}
          <DialogActions
            cancel={close}
            busy={busy}
            note={
              <button
                className={outline}
                disabled={busy}
                onClick={() => {
                  setReview(undefined);
                  setError("");
                }}
              >
                Back
              </button>
            }
          >
            <button
              className={primary}
              disabled={busy || !ready(review)}
              onClick={() => void apply(review)}
            >
              {busy ? "Applying…" : "Apply changes"}
            </button>
          </DialogActions>
        </>
      ) : (
        <form
          onSubmit={(e) => {
            e.preventDefault();
            void check();
          }}
        >
          <p className="mt-0 mb-3 text-sm leading-relaxed text-muted">
            Harnesses read their instructions every time they start, so keep
            this short.
          </p>
          <textarea
            aria-label="What the instructions should say"
            className="h-44 resize-y font-mono text-xs leading-relaxed"
            value={text}
            required
            disabled={busy}
            onChange={(e) => setText(e.target.value)}
          />
          {folder.project && !folder.gone && (
            <div
              className={cn(seg, "mt-3 w-max max-w-full")}
              role="group"
              aria-label="Where it applies"
            >
              {[false, true].map((only) => (
                <button
                  key={String(only)}
                  type="button"
                  className={cn(segButton, "min-w-0 shrink")}
                  aria-pressed={project === only}
                  disabled={busy}
                  onClick={() => setProject(only)}
                >
                  <span className="truncate">
                    {only ? "Only in " + folder.name : "In every project"}
                  </span>
                </button>
              ))}
            </div>
          )}
          {project && (
            <p className="mt-2 mb-0 text-sm text-muted">
              These files are part of the project, so everyone who works on it
              gets them.
            </p>
          )}
          <h3 className="mt-4 mb-1.5 text-sm font-medium text-ink">
            Harnesses
          </h3>
          <div
            className={cn(
              members,
              "max-h-none rounded-lg border border-line p-1",
            )}
          >
            {hosts.map((host) => (
              <label
                key={host.harness}
                className={cn(
                  member,
                  "py-1",
                  !able(host) && "cursor-default text-muted",
                )}
              >
                <input
                  type="checkbox"
                  disabled={busy || !able(host)}
                  checked={able(host) && !off.includes(host.harness)}
                  onChange={() =>
                    setOff(
                      off.includes(host.harness)
                        ? off.filter((name) => name !== host.harness)
                        : [...off, host.harness],
                    )
                  }
                />
                <HarnessLogo name={host.harness} className="size-4" />
                <span>{host.harness}</span>
                {!project && (
                  <small className="truncate" title={host.file ?? undefined}>
                    {host.file
                      ? short(host.file, home)
                      : "Has no file for every project"}
                  </small>
                )}
              </label>
            ))}
          </div>
          <label className="mt-3 mb-0 flex w-fit items-center gap-2 text-sm font-normal">
            <input
              type="checkbox"
              checked={remove}
              disabled={busy}
              onChange={(e) => setRemove(e.target.checked)}
            />
            Delete the note afterwards
          </label>
          {problem}
          <DialogActions cancel={close} busy={busy}>
            <button
              className={primary}
              disabled={busy || !text.trim() || !chosen.length}
            >
              {busy ? "Checking…" : "Review"}
            </button>
          </DialogActions>
        </form>
      )}
    </Dialog>
  );
}
