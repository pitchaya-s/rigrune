import { useEffect, useRef, useState, type ReactNode } from "react";
import { call } from "../lib/hosts";
import { Prose } from "../components/Prose";
import { cn, outline, primary } from "../components/ui";
import { ServerOutput, told } from "../mcp/ServerOutput";
import type { Review } from "./reviews";
import { hostKey, label } from "./stations";

type Failure = { id: string; name: string; reason: string; machine: string };
type Test = {
  /** The plans it belongs to. A changed plan needs a new test. */
  plans: string;
  failures?: Failure[];
};

const plansOf = (reviews: Review[]) =>
  JSON.stringify(
    reviews.map((r) => [hostKey(r.station.machine), r.plan.review]),
  );

async function failing({ station, plan }: Review): Promise<Failure[]> {
  const { servers } = plan;
  if (!servers?.length) return [];
  const { machine } = station;
  const action = { action: "mcptry", servers };
  const { failed } = await call<{ failed: Omit<Failure, "machine">[] }>(
    machine,
    action,
  ).catch(() => {
    // Another machine can have a version without this test.
    return { failed: [] };
  });
  return failed.map((f) => ({ ...f, machine: label(machine) }));
}

/** Tries the MCP servers that these plans add before they go ahead. */
export function useServerTest(reviews: Review[]) {
  const plans = plansOf(reviews);
  const servers = reviews.flatMap((r) => r.plan.servers ?? []).length;
  const [test, setTest] = useState<Test>();
  const running = useRef(false);
  // Leaving the review or changing its plans ends a test.
  useEffect(
    () => () => {
      running.current = false;
    },
    [plans],
  );
  function stop() {
    running.current = false;
    setTest(undefined);
  }
  async function start(go: () => void) {
    if (!servers) return go();
    running.current = true;
    setTest({ plans });
    const failures = (await Promise.all(reviews.map(failing))).flat();
    if (!running.current) return;
    stop();
    if (failures.length) setTest({ plans, failures });
    else go();
  }
  return {
    servers,
    start,
    stop,
    test: test?.plans === plans ? test : undefined,
  };
}
type ServerTest = ReturnType<typeof useServerTest>;

export function ServerProblems({ tested }: { tested: ServerTest }) {
  const failures = tested.test?.failures;
  const top = useRef<HTMLElement>(null);
  useEffect(() => {
    if (failures) top.current?.scrollIntoView({ block: "nearest" });
  }, [failures]);
  if (!failures) return null;
  const several = new Set(failures.map((f) => f.machine)).size > 1;
  const title =
    failures.length === 1
      ? "This MCP server doesn't work"
      : "These MCP servers don't work";
  return (
    <section
      ref={top}
      aria-label={title}
      className="mt-4 scroll-mb-24 rounded-lg bg-warn-bg px-3.25 py-2.5"
    >
      <h3 className="my-0 text-base text-warn">{title}</h3>
      {failures.map(({ id, name, reason: text, machine }) => {
        const { reason, output } = told(text);
        return (
          <div key={machine + id} role="alert" className="mt-2.5">
            <b>{name}</b>
            {several && <span className="text-muted"> on {machine}</span>}
            <p className="my-0.5 text-ink">
              <Prose>{reason}</Prose>
            </p>
            {output && (
              <ServerOutput className="mt-1.5 mb-0 max-h-32 bg-surface">
                {output}
              </ServerOutput>
            )}
          </div>
        );
      })}
    </section>
  );
}

/** The button that applies the plans, through the test. */
export function ApplyTested({
  tested: { servers, test, start, stop },
  go,
  disabled,
  children,
}: {
  tested: ServerTest;
  go: () => void;
  disabled: boolean;
  children: ReactNode;
}) {
  if (!test)
    return (
      <button
        className={cn(primary, "shrink-0")}
        disabled={disabled}
        onClick={() => start(go)}
      >
        {children}
      </button>
    );
  if (test.failures)
    return (
      <button
        autoFocus
        className={cn(primary, "shrink-0")}
        disabled={disabled}
        onClick={go}
      >
        Deploy anyway
      </button>
    );
  return (
    <>
      <span role="status" className="text-sm text-muted">
        {servers === 1
          ? "Testing the MCP server…"
          : "Testing " + servers + " MCP servers…"}
      </span>
      <button
        className={cn(outline, "shrink-0")}
        onClick={() => {
          stop();
          go();
        }}
      >
        Skip the test
      </button>
    </>
  );
}
