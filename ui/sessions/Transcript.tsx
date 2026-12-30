import { ArrowDown, ArrowUp, Copy, Play } from "lucide-react";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import { alert, cn, outline, primary } from "../components/ui";
import { DetailPane } from "../library/DetailPane";
import { call, type Machine } from "../lib/hosts";
import { useNow } from "../lib/now";
import { when } from "../lib/when";
import { Markdown } from "./Markdown";
import {
  has,
  readSession,
  resumeSession,
  type Message,
  type Session,
  type Whole,
} from "./search";

/** Messages that the same side wrote in a row, with the place of each. */
function turns(messages: Message[]) {
  const all: { mine: boolean; time: string; said: [number, string][] }[] = [];
  messages.forEach(({ mine, time, text }, i) => {
    const last = all.at(-1);
    if (last?.mine === mine) last.said.push([i, text]);
    else all.push({ mine, time, said: [[i, text]] });
  });
  return all;
}

export function Transcript({
  machine,
  home,
  session,
  words,
  close,
}: {
  machine: Machine;
  home: string;
  session: Session;
  words: string[];
  close: () => void;
}) {
  const [whole, setWhole] = useState<Whole>();
  const [problem, setProblem] = useState("");
  const [copied, setCopied] = useState(false);
  const [starting, setStarting] = useState(false);
  const now = useNow();
  const { harness, id, updated } = session;
  useEffect(() => {
    let live = true;
    call<Whole>(machine, readSession(session))
      .then((data) => {
        if (!live) return;
        setWhole(data);
        setProblem("");
      })
      .catch((e) => live && setProblem(String(e)));
    return () => {
      live = false;
    };
    // The list makes new objects for the same sessions.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [machine, harness, id, updated]);

  const messages = useMemo(() => whole?.messages ?? [], [whole]);
  const matches = useMemo(() => {
    const full = messages.flatMap((m, i) => (has(m.text, words) ? [i] : []));
    // The words can be in different messages.
    return full.length
      ? full
      : messages.flatMap((m, i) =>
          words.some((word) => has(m.text, [word])) ? [i] : [],
        );
  }, [messages, words]);
  const list = useRef<HTMLDivElement>(null);
  const [at, setAt] = useState(0);
  const go = (index: number) => {
    setAt(index);
    const message = list.current?.querySelector(
      `[data-message="${matches[index]}"]`,
    );
    const word = message?.querySelector("mark") ?? message;
    word?.scrollIntoView({ block: "center" });
    // What comes into view gets its real height, which moves the rest.
    requestAnimationFrame(() => word?.scrollIntoView({ block: "center" }));
  };
  const start = matches.indexOf(session.message ?? -1);
  useLayoutEffect(() => {
    if (matches.length) go(Math.max(start, 0));
    // Only for another session or another search.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [matches]);
  useEffect(() => {
    if (!copied) return;
    const timer = setTimeout(() => setCopied(false), 2000);
    return () => clearTimeout(timer);
  }, [copied]);

  const command = whole?.command;
  async function resume() {
    setStarting(true);
    setProblem("");
    try {
      await call(machine, resumeSession(session));
    } catch (e) {
      setProblem(String(e));
    } finally {
      setStarting(false);
    }
  }
  return (
    <DetailPane
      label="Session"
      className="h-full"
      title={session.title}
      path={session.cwd}
      home={home}
      machine={machine}
      changed={() => {}}
      busy={false}
      setBusy={() => {}}
      close={close}
      expands
      navigation={
        <div className="flex flex-wrap items-center gap-2 pb-3">
          {!machine.alias && (
            <button
              className={primary}
              disabled={!whole || whole.gone || starting}
              title={`Open this session in ${harness}, in a terminal`}
              onClick={() => void resume()}
            >
              <Play />
              Resume
            </button>
          )}
          <button
            className={outline}
            disabled={!command || whole.gone}
            title={
              machine.alias && command
                ? `Run it on ${machine.alias}: ${command}`
                : command
            }
            onClick={() =>
              void navigator.clipboard
                .writeText(command!)
                .then(() => setCopied(true))
                .catch(() => setProblem(`Couldn’t copy. Run ${command}`))
            }
          >
            <Copy />
            {copied ? "Copied" : "Copy command"}
          </button>
          {words.length > 0 && matches.length > 0 && (
            <div className="ml-auto flex items-center gap-0.5 text-muted">
              <span className="mr-1 text-xs tabular-nums" aria-live="polite">
                {at + 1} of {matches.length}
              </span>
              <button
                aria-label="Previous match"
                title="Previous match"
                onClick={() => go((at + matches.length - 1) % matches.length)}
              >
                <ArrowUp />
              </button>
              <button
                aria-label="Next match"
                title="Next match"
                onClick={() => go((at + 1) % matches.length)}
              >
                <ArrowDown />
              </button>
            </div>
          )}
        </div>
      }
    >
      <div ref={list} className="min-h-0 flex-1 overflow-auto px-5 pb-6">
        {problem && (
          <p role="alert" className={cn(alert, "mb-0")}>
            {problem}
          </p>
        )}
        {whole?.gone && (
          <p className={cn(alert, "mb-0")}>
            The folder of this session is gone, so {harness} can’t open it
            again.
          </p>
        )}
        {!whole && !problem && <p className="text-muted">Reading session…</p>}
        <div className="mx-auto max-w-[78ch]">
          {turns(messages).map((turn) => (
            <section
              key={turn.said[0][0]}
              className={cn(
                "mt-4 [contain-intrinsic-size:auto_120px] [content-visibility:auto]",
                turn.mine && "rounded-lg bg-bg px-3.5 py-2.5",
              )}
            >
              <h3 className="m-0 flex items-center gap-1.75 text-xs font-medium text-muted">
                {!turn.mine && <HarnessLogo name={harness} />}
                {turn.mine ? "You" : harness}
                <span className="ml-auto font-normal">
                  {turn.time && when(Date.parse(turn.time) / 1000, now)}
                </span>
              </h3>
              {turn.said.map(([i, text]) => (
                <div key={i} data-message={i}>
                  <Markdown text={text} words={words} />
                </div>
              ))}
            </section>
          ))}
        </div>
      </div>
    </DetailPane>
  );
}
