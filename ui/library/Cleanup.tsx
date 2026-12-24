import { useState } from "react";
import type { LibraryWorkspace } from "../app/useLibraryWorkspace";
import { short } from "../app/navigation";
import { Dialog, DialogActions } from "../components/Dialog";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import { Prose } from "../components/Prose";
import { alert, cn, outline, primary } from "../components/ui";
import { ReviewedPlan } from "../deploy/PlannedChanges";
import { ready, startReview, type Review } from "../deploy/reviews";
import { firstHeadCell, headCell, matrix, rowHead } from "../deploy/styles";
import { displayName } from "../lib/kinds";
import { toggle, type Resource } from "../lib/types";
import { tokenCount, type Activity } from "./activity";
import { cleanup, KEPT, reaches, type Cleanable } from "./cleanable";

const list = new Intl.ListFormat("en");

/** Moves skills out of folders that many harnesses read, and keeps each one
 * where it's used. */
export function Cleanup({
  model,
  activity,
  skills,
  done,
  close,
}: {
  model: LibraryWorkspace;
  activity: Activity;
  skills: Cleanable[];
  done: (review: string, count: number) => void;
  close: () => void;
}) {
  const {
    snapshot,
    source,
    library: { machine, request, setSnapshot, setBusy },
  } = model;
  const [left, setLeft] = useState<string[]>([]);
  const [keep, setKeep] = useState<Record<string, string[]>>({});
  const [review, setReview] = useState<Review>();
  const [working, setWorking] = useState(false);
  const [error, setError] = useState("");
  const kept = ({ item, wanted }: Cleanable) => keep[item.id] ?? wanted;
  const chosen = skills.filter(({ item }) => !left.includes(item.id));
  const harnesses = snapshot.harnesses
    .map((h) => h.name)
    .filter((name) => skills.some(({ use }) => name in (use.tokens ?? {})));
  const saved = harnesses
    .map((name) => ({
      name,
      tokens: chosen
        .filter((skill) => !reaches(snapshot, name, kept(skill)))
        .reduce((sum, { use }) => sum + (use.tokens?.[name] ?? 0), 0),
    }))
    .filter(({ name, tokens }) => tokens && activity.recorded.includes(name))
    .sort((a, b) => b.tokens - a.tokens);
  const repeated = ({ id, name }: Resource) =>
    skills.some(({ item }) => item.name === name && item.id !== id);
  const dashed = chosen.some((skill) =>
    harnesses.some(
      (name) =>
        name in (skill.use.tokens ?? {}) &&
        !kept(skill).includes(name) &&
        reaches(snapshot, name, kept(skill)),
    ),
  );
  const notes = [
    dashed &&
      "A dash means the harness also reads the folder of one you ticked, so the skill still loads there.",
    harnesses.includes("Cursor") &&
      "Cursor doesn’t record which skills it uses. Tick the ones it needs.",
  ].filter(Boolean);
  const sections = [
    { title: "Not used", rows: skills.filter((s) => !s.wanted.length) },
    {
      title: "Used in some harnesses",
      rows: skills.filter((s) => s.wanted.length),
    },
  ].filter(({ rows }) => rows.length);

  async function run(work: () => Promise<void>) {
    setBusy(true);
    setWorking(true);
    setError("");
    try {
      await work();
    } catch (e) {
      setError(String(e));
    } finally {
      setWorking(false);
      setBusy(false);
    }
  }
  const check = () =>
    run(async () => {
      const places = chosen.map((s) => [s.item.id, kept(s)] as const);
      const payload = cleanup(snapshot.version, Object.fromEntries(places));
      setReview(await startReview({ machine, data: source }, payload));
    });
  const apply = ({ payload, plan }: Review) =>
    run(async () => {
      const data = await request<typeof source>({
        ...payload,
        review: plan.review,
      });
      setSnapshot(data);
      done(plan.review, chosen.length);
    });
  const problem = error && (
    <p role="alert" className={cn(alert, "mt-3 mb-0 text-sm wrap-anywhere")}>
      <Prose>{error}</Prose>
    </p>
  );
  if (review)
    return (
      <Dialog
        title="Clean up skills"
        close={close}
        busy={working}
        className="w-[min(680px,calc(94vw/var(--ui-scale)))]"
      >
        <ReviewedPlan review={review} choose={() => {}} />
        {problem}
        <DialogActions
          cancel={close}
          busy={working}
          note={
            <button
              className={outline}
              disabled={working}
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
            disabled={working || !ready(review)}
            onClick={() => void apply(review)}
          >
            {working ? "Applying…" : "Apply changes"}
          </button>
        </DialogActions>
      </Dialog>
    );
  return (
    <Dialog
      title="Clean up skills"
      close={close}
      busy={working}
      className="flex max-h-[calc(90vh/var(--ui-scale))] w-[min(940px,calc(94vw/var(--ui-scale)))] flex-col overflow-hidden"
    >
      <p className="mt-0 mb-3.5 max-w-[78ch] text-sm leading-relaxed text-muted">
        Most harnesses read the same folder, so a skill there loads in all of
        them. RigRune moves these to its library and deploys each one only where
        it’s ticked, from the collection {KEPT}. Ticks show where you used it in
        the last {activity.days} days.
      </p>
      <div className="min-h-0 flex-1 overflow-auto rounded-lg border border-line">
        <table
          className={cn("min-w-full border-separate border-spacing-0", matrix)}
        >
          <thead>
            <tr>
              <th className={cn(firstHeadCell, "w-full max-w-none min-w-56")}>
                Skill
              </th>
              {harnesses.map((name) => (
                <th
                  key={name}
                  className={cn(
                    headCell,
                    "w-18 max-w-none min-w-18 px-0.5 py-2 text-center font-normal",
                  )}
                >
                  <HarnessLogo name={name} className="size-4.5" />
                  <span className="mt-1 block text-2xs leading-3.5 whitespace-normal">
                    {name}
                  </span>
                </th>
              ))}
            </tr>
          </thead>
          {sections.map(({ title, rows }) => {
            const ids = rows.map(({ item }) => item.id);
            const off = ids.filter((id) => left.includes(id)).length;
            return (
              <tbody key={title}>
                <tr>
                  <th
                    colSpan={harnesses.length + 1}
                    scope="rowgroup"
                    className="border-b border-line bg-bg px-3.5 py-0 text-left text-sm font-medium"
                  >
                    <label className="m-0 flex w-fit items-center gap-2.5 py-2">
                      <input
                        type="checkbox"
                        checked={!off}
                        ref={(box) => {
                          if (box)
                            box.indeterminate = off > 0 && off < ids.length;
                        }}
                        disabled={working}
                        onChange={() =>
                          setLeft([
                            ...left.filter((id) => !ids.includes(id)),
                            ...(off ? [] : ids),
                          ])
                        }
                      />
                      {title}
                      <span className="font-normal text-muted">
                        {rows.length}
                      </span>
                    </label>
                  </th>
                </tr>
                {rows.map((skill) => {
                  const { item, use } = skill;
                  const on = !left.includes(item.id);
                  const now = kept(skill);
                  return (
                    <tr key={item.id} className={cn(!on && "opacity-55")}>
                      <th
                        scope="row"
                        className={cn(rowHead, "max-w-0 py-0 text-sm")}
                      >
                        <label
                          className="m-0 flex items-center gap-2.5 py-2"
                          title={short(item.path, snapshot.home)}
                        >
                          <input
                            type="checkbox"
                            checked={on}
                            disabled={working}
                            onChange={() => setLeft(toggle(left, item.id))}
                          />
                          <span className="truncate">{displayName(item)}</span>
                          {repeated(item) && (
                            <small className="truncate font-normal text-muted">
                              {short(
                                item.path.slice(0, item.path.lastIndexOf("/")),
                                snapshot.home,
                              )}
                            </small>
                          )}
                        </label>
                      </th>
                      {harnesses.map((name) => {
                        const uses = use.uses?.[name];
                        const ticked = now.includes(name);
                        const by =
                          !ticked && reaches(snapshot, name, now)
                            ? snapshot.skillSources![name].home.find((h) =>
                                now.includes(h),
                              )
                            : undefined;
                        const about = uses
                          ? `Used ${uses === 1 ? "once" : uses + " times"}`
                          : by
                            ? `Also reads ${by}’s folder`
                            : undefined;
                        return (
                          <td
                            key={name}
                            title={about}
                            className="border-b border-line p-0 text-center text-xs text-muted tabular-nums"
                          >
                            {use.tokens?.[name] !== undefined && (
                              <label className="relative m-0 grid h-9 place-items-center">
                                <input
                                  type="checkbox"
                                  aria-label={`Keep ${displayName(item)} in ${name}${about ? ". " + about : ""}`}
                                  checked={ticked}
                                  ref={(box) => {
                                    if (box) box.indeterminate = !!by;
                                  }}
                                  disabled={working || !on}
                                  onChange={() =>
                                    setKeep({
                                      ...keep,
                                      [item.id]: toggle(now, name),
                                    })
                                  }
                                />
                                {uses && (
                                  <span
                                    aria-hidden
                                    className="absolute left-[calc(50%+13px)] font-normal"
                                  >
                                    {uses}
                                  </span>
                                )}
                              </label>
                            )}
                          </td>
                        );
                      })}
                    </tr>
                  );
                })}
              </tbody>
            );
          })}
        </table>
      </div>
      {notes.length > 0 && (
        <p className="mt-3 mb-0 text-sm leading-relaxed text-muted">
          {notes.join(" ")}
        </p>
      )}
      {problem}
      <DialogActions
        cancel={close}
        busy={working}
        note={
          <span className="text-sm text-muted">
            {saved.length > 0 &&
              `Saves about ${list.format(
                saved
                  .slice(0, 3)
                  .map(
                    ({ name, tokens }, i) =>
                      `${tokenCount(tokens)}${i ? "" : " tokens per session"} in ${name}`,
                  ),
              )}`}
          </span>
        }
      >
        <button
          className={primary}
          disabled={working || !chosen.length}
          onClick={() => void check()}
        >
          {working
            ? "Checking…"
            : `Review ${chosen.length === 1 ? "1 skill" : chosen.length + " skills"}`}
        </button>
      </DialogActions>
    </Dialog>
  );
}
