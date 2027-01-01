import { Check, Minus, RefreshCw, TriangleAlert } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { DialogActions } from "../components/Dialog";
import {
  HarnessForm,
  type Installed,
} from "../components/harnesses/HarnessForm";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import { effortName } from "../components/harnesses/models";
import { cn, dangerous, eyebrow, outline, primary } from "../components/ui";
import { call, type Machine } from "../lib/hosts";
import { useStored } from "../lib/stored";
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
  /** The models and efforts of the last results, except for default ones. */
  models?: Record<string, string>;
  efforts?: Record<string, string>;
  /** By harness, then by prompt. A missing one hasn't started. */
  results?: Record<string, ("busy" | Result)[]>;
};

/** An installed harness, and whether it has the skill already. */
type Able = Installed & { has: boolean };
const isChoice = (value: unknown): value is Record<string, string> =>
  typeof value === "object" && value !== null;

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
  const [able, setAble] = useState<Able[]>();
  /** Whether RigRune there can start a test with another model. */
  const [choice, setChoice] = useState(false);
  const [models, setModels] = useStored("library:test-models", {}, isChoice);
  const [efforts, setEfforts] = useStored("library:test-efforts", {}, isChoice);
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
    call<{ harnesses: Able[]; models?: boolean }>(machine, {
      action: "trial",
      operation: "harnesses",
      id,
    })
      .then((data) => {
        if (!live) return;
        setAble(data.harnesses);
        setChoice(!!data.models);
      })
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
      models: choice ? models : {},
      efforts: Object.fromEntries(
        offered.flatMap(({ name, efforts: able }) =>
          able && efforts[name] ? [[name, efforts[name]]] : [],
        ),
      ),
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
            model: choice ? models[harness] : undefined,
            effort: offered.find((h) => h.name === harness)?.efforts
              ? efforts[harness]
              : undefined,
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
      <HarnessForm
        machine={machine}
        title="Prompts"
        prompt={test.text}
        setPrompt={(text) => setTest({ ...test, text })}
        placeholder={"Fill in this form\nMerge these two files"}
        hint="One on each line, without the name of the skill."
        harnesses={able && offered}
        many
        chosen={chosen}
        choose={(harnesses) => setTest({ ...test, harnesses })}
        models={choice ? models : undefined}
        setModel={(harness, model) =>
          setModels({ ...models, [harness]: model })
        }
        efforts={efforts}
        setEffort={(harness, effort) =>
          setEfforts({ ...efforts, [harness]: effort })
        }
        error={error}
        note={total > 0 && `${counted(total, "session")}. They use your quota.`}
        action="Start"
        start={() => void start()}
        close={close}
      >
        <p className="mt-3 mb-0 text-sm leading-relaxed text-muted">
          Each harness starts in an empty folder and stops once it opens the
          skill. It can’t change files or run commands.
        </p>
      </HarnessForm>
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
            {test.models?.[shown.harness] && (
              <span className="font-normal">
                with {test.models[shown.harness]}
              </span>
            )}
            {test.efforts?.[shown.harness] && (
              <span className="font-normal">
                at {effortName(test.efforts[shown.harness]).toLowerCase()}{" "}
                effort
              </span>
            )}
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
