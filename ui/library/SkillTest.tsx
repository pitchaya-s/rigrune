import { Check, Minus, RefreshCw, TriangleAlert } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { DialogActions } from "../components/Dialog";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import {
  alert,
  cn,
  dangerous,
  eyebrow,
  member,
  members,
  outline,
  primary,
} from "../components/ui";
import { call, type Machine } from "../lib/hosts";
import { usePreferences } from "../settings/preferences";

/** What one session did with one prompt. */
type Result = {
  opened?: boolean;
  /** The answer, when the skill stayed closed. */
  said?: string;
  /** Why this harness may not find the skill. */
  note?: string;
  problem?: string;
  stopped?: boolean;
  seconds?: number;
};
type Test = {
  text: string;
  harnesses?: string[];
  /** By harness, then by prompt. A missing one hasn't started. */
  results?: Record<string, ("busy" | Result)[]>;
};

/** Tests use quota, so closing the dialog doesn't lose what they found. */
const kept = new Map<string, Test>();

const lines = (text: string) =>
  text
    .split("\n")
    .map((line) => line.trim())
    .filter(Boolean);
const counted = (n: number, noun: string) =>
  `${n} ${noun}${n === 1 ? "" : "s"}`;

/** Tries prompts and shows which harnesses open the skill. */
export function SkillTest({
  machine,
  id,
  close,
}: {
  machine: Machine;
  id: string;
  close: () => void;
}) {
  const key = machine.alias + " " + id;
  const [test, setTest] = useState<Test>(() => kept.get(key) ?? { text: "" });
  const [able, setAble] = useState<{ name: string; has: boolean }[]>();
  const [error, setError] = useState("");
  const [running, setRunning] = useState(false);
  const [shown, setShown] = useState<{ harness: string; row: number }>();
  /** Stops the tests that are going on. */
  const stop = useRef<() => void>(undefined);
  const {
    hiddenHarnesses: [hidden],
  } = usePreferences();
  useEffect(() => {
    kept.set(key, test);
  }, [key, test]);
  useEffect(() => () => stop.current?.(), []);
  useEffect(() => {
    let live = true;
    call<{ harnesses: { name: string; has: boolean }[] }>(machine, {
      action: "trial",
      operation: "harnesses",
      id,
    })
      .then((data) => live && setAble(data.harnesses))
      .catch((e) => live && setError(String(e)));
    return () => {
      live = false;
    };
  }, [machine, id]);

  const offered = able?.filter((h) => !hidden.includes(h.name)) ?? [];
  // Results keep the harnesses they came from, whatever is installed now.
  const chosen = test.results
    ? Object.keys(test.results)
    : offered
        .filter((h) => test.harnesses?.includes(h.name) ?? h.has)
        .map((h) => h.name);
  const prompts = lines(test.text);
  const total = prompts.length * chosen.length;

  async function start() {
    const batch = crypto.randomUUID();
    let stopped = false;
    let again: number | undefined;
    stop.current = () => {
      stopped = true;
      const ask = () =>
        void call(machine, {
          action: "trial",
          operation: "stop",
          batch,
        }).catch(() => {});
      ask();
      // For a session that was only about to start.
      again ??= window.setInterval(ask, 1000);
    };
    const put = (harness: string, row: number, result: "busy" | Result) =>
      setTest((old) => {
        const column = [...(old.results?.[harness] ?? [])];
        column[row] = result;
        return { ...old, results: { ...old.results, [harness]: column } };
      });
    setTest({
      text: prompts.join("\n"),
      harnesses: chosen,
      results: Object.fromEntries(chosen.map((name) => [name, []])),
    });
    setShown(undefined);
    setRunning(true);
    // One session at a time in each harness, as someone would use it.
    await Promise.all(
      chosen.map(async (harness) => {
        for (const [row, prompt] of prompts.entries()) {
          if (stopped) return;
          put(harness, row, "busy");
          const result = await call<Result>(machine, {
            action: "trial",
            operation: "start",
            id,
            harness,
            prompt,
            batch,
          }).catch((e) => ({ problem: String(e) }));
          put(harness, row, result);
        }
      }),
    );
    clearInterval(again);
    stop.current = undefined;
    setRunning(false);
  }

  if (!test.results)
    return (
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void start();
        }}
      >
        <label className="mt-0 mb-1.5" htmlFor="test-prompts">
          Prompts
        </label>
        <textarea
          id="test-prompts"
          autoFocus
          className="h-28 min-h-20 [font-family:inherit] text-sm"
          value={test.text}
          placeholder={"Fill in this form\nMerge these two files"}
          onChange={(e) => setTest({ ...test, text: e.target.value })}
        />
        <p className="mt-1.5 mb-4 text-sm text-muted">
          One on each line. Write them as you would ask, without the name of the
          skill.
        </p>
        <h3 className="mt-4 mb-1.5 text-sm font-medium text-ink">Harnesses</h3>
        {able && !offered.length && (
          <p className="m-0 text-muted">No harness is installed here.</p>
        )}
        {!able && !error && (
          <p className="m-0 text-muted">Looking for harnesses…</p>
        )}
        {offered.length > 0 && (
          <div
            className={cn(
              members,
              "grid max-h-none grid-cols-2 rounded-lg border border-line p-1",
            )}
          >
            {offered.map(({ name, has }) => (
              <label key={name} className={cn(member, "py-1")}>
                <input
                  type="checkbox"
                  checked={chosen.includes(name)}
                  onChange={() =>
                    setTest({
                      ...test,
                      harnesses: chosen.includes(name)
                        ? chosen.filter((other) => other !== name)
                        : [...chosen, name],
                    })
                  }
                />
                <HarnessLogo name={name} className="size-4" />
                <span className="truncate">{name}</span>
                {!has && (
                  <small title="It gets the skill for the test only">
                    Added for the test
                  </small>
                )}
              </label>
            ))}
          </div>
        )}
        <p className="mt-3 mb-0 text-sm leading-relaxed text-muted">
          Each harness starts in an empty folder. It can read files but not
          change them or run commands, and stops once the skill is open.
        </p>
        {error && (
          <p role="alert" className={cn(alert, "mt-3 mb-0 text-sm")}>
            {error}
          </p>
        )}
        <DialogActions
          cancel={close}
          note={
            total > 0 && (
              <span className="text-sm text-muted">
                {counted(total, "session")}. They use your quota.
              </span>
            )
          }
        >
          <button className={primary} disabled={!total}>
            Start
          </button>
        </DialogActions>
      </form>
    );

  const { results } = test;
  const all = chosen.flatMap((name) => results[name] ?? []);
  const done = all.filter((r): r is Result => !!r && r !== "busy");
  const opened = done.filter((r) => r.opened).length;
  const detail = shown && results[shown.harness]?.[shown.row];
  return (
    <>
      <p className="mt-0 mb-3 text-muted" aria-live="polite">
        {running
          ? `${done.length} of ${counted(total, "session")} done`
          : `Opened in ${opened} of ${counted(done.filter((r) => !r.stopped).length, "session")}`}
      </p>
      <div className="max-h-[50vh] overflow-auto">
        <table className="w-full border-collapse">
          <thead>
            <tr>
              <th
                className={cn(eyebrow, "border-b border-line py-2 text-left")}
              >
                Prompt
              </th>
              {chosen.map((name) => (
                <th
                  key={name}
                  className="w-11 border-b border-line py-2"
                  title={name}
                >
                  <span role="img" aria-label={name}>
                    <HarnessLogo name={name} className="mx-auto block size-4" />
                  </span>
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {prompts.map((prompt, row) => (
              <tr key={row}>
                <td className="border-b border-line py-2 pr-3 wrap-anywhere">
                  {prompt}
                </td>
                {chosen.map((harness) => (
                  <td
                    key={harness}
                    className="border-b border-line text-center"
                  >
                    <Cell
                      harness={harness}
                      result={results[harness]?.[row]}
                      pressed={shown?.harness === harness && shown.row === row}
                      show={() => setShown({ harness, row })}
                    />
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {shown && detail && detail !== "busy" ? (
        <section className="mt-4 rounded-lg bg-bg px-3.5 py-2.5">
          <h3 className="m-0 flex items-center gap-1.75 text-sm font-medium text-ink">
            <HarnessLogo name={shown.harness} className="size-4" />
            {shown.harness}
            <span className="font-normal text-muted">
              {outcome(detail)}
              {detail.seconds !== undefined &&
                `, ${counted(detail.seconds, "second")}`}
            </span>
          </h3>
          {(detail.problem || detail.said) && (
            <p className="mt-1.5 mb-0 max-h-40 overflow-auto text-sm leading-relaxed wrap-anywhere whitespace-pre-wrap">
              {detail.problem || detail.said}
            </p>
          )}
          {detail.note && (
            <p className="mt-2 mb-0 text-sm leading-relaxed text-muted wrap-anywhere">
              {detail.note}
            </p>
          )}
        </section>
      ) : (
        done.length > 0 && (
          <p className="mt-3 mb-0 text-sm text-muted">
            Select a result to see what happened.
          </p>
        )
      )}
      <DialogActions
        cancel={close}
        label="Close"
        note={
          !running && (
            <button
              type="button"
              className={outline}
              onClick={() => setTest({ ...test, results: undefined })}
            >
              Change prompts
            </button>
          )
        }
      >
        {running ? (
          <button
            type="button"
            className={dangerous}
            onClick={() => stop.current?.()}
          >
            Stop
          </button>
        ) : (
          <button
            type="button"
            className={primary}
            onClick={() => void start()}
          >
            Run again
          </button>
        )}
      </DialogActions>
    </>
  );
}

const outcome = (result: Result) =>
  result.stopped
    ? "Stopped"
    : result.opened
      ? "Opened the skill"
      : result.problem
        ? "Failed"
        : "Didn’t open the skill";

function Cell({
  harness,
  result,
  pressed,
  show,
}: {
  harness: string;
  result?: "busy" | Result;
  pressed: boolean;
  show: () => void;
}) {
  if (!result || (result !== "busy" && result.stopped))
    return (
      <span className="text-muted" title={result ? "Stopped" : "Not started"}>
        ·
      </span>
    );
  if (result === "busy")
    return (
      <span role="img" aria-label={`${harness} is working`}>
        <RefreshCw className="mx-auto size-3.75 animate-spin text-purple" />
      </span>
    );
  const label = `${harness}: ${outcome(result)}`;
  return (
    <button
      aria-label={label}
      title={label}
      aria-pressed={pressed}
      className="mx-auto size-8 min-h-0 justify-center p-0 aria-pressed:bg-bg"
      onClick={show}
    >
      {result.opened ? (
        <Check className="size-4 text-green" />
      ) : result.problem ? (
        <TriangleAlert className="size-4 text-warn" />
      ) : (
        <Minus className="size-4 text-muted" />
      )}
    </button>
  );
}
