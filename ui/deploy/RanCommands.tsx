import { Ban, Hand, Search } from "lucide-react";
import { useEffect, useState } from "react";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import {
  gridHeader,
  gridRow,
  sortRows,
  useTableSort,
} from "../components/ResourceGrid";
import {
  alert,
  bareInput,
  change,
  cn,
  inputBox,
  outline,
  placeholder,
  seg,
  segButton,
} from "../components/ui";
import { call, type Machine } from "../lib/hosts";
import { useNow } from "../lib/now";
import { ago } from "../library/activity";
import { listRules, type Decision, type Host } from "./rules";

type Command = {
  command: string;
  /** Why it may deserve a rule. */
  why: string | null;
  count: number;
  last: string;
  harnesses: Record<string, { count: number; decision: Decision | null }>;
};
type Ran = {
  days: number;
  recorded: string[];
  total: number;
  commands: Command[];
};
type Decided = Record<string, Record<string, Decision>>;

const FIRST = 25;
type SortKey = "command" | "why" | "count" | "last";
const columns: [SortKey, string, boolean?][] = [
  ["command", "Command"],
  ["why", "What it does"],
  ["count", "Ran", true],
  ["last", "Last"],
];
const grid = {
  gridTemplateColumns:
    "minmax(130px,1fr) minmax(120px,1.1fr) 56px 92px 92px 164px",
};
const states = { block: "Blocked", ask: "Asks first" };

/** What agents ran lately, so that people can see what deserves a rule. */
export function RanCommands({
  machine,
  hosts,
  rules,
  set,
}: {
  machine: Machine;
  hosts: Host[];
  /** Changes when a rule does. */
  rules: object;
  set: (command: string, decision: Decision) => void;
}) {
  const [ran, setRan] = useState<Ran>();
  const now = useNow();
  const [decided, setDecided] = useState<Decided>();
  const [problem, setProblem] = useState("");
  const [attempt, retry] = useState(0);
  const [everything, setEverything] = useState(false);
  const [query, setQuery] = useState("");
  const [limit, setLimit] = useState(FIRST);
  const { sort, heading } = useTableSort<SortKey>();
  const names = hosts.map((host) => host.harness).join(",");
  useEffect(() => {
    let live = true;
    setProblem("");
    call<Ran>(machine, {
      action: "commands",
      harnesses: names ? names.split(",") : [],
    })
      .then((ran) => live && setRan(ran))
      .catch((e) => live && setProblem(String(e).replace(/^(Error: )+/, "")));
    return () => {
      live = false;
    };
  }, [machine, names, attempt]);
  // Reading the logs again for every rule would take seconds.
  useEffect(() => {
    if (!ran) return;
    let live = true;
    call<{ decided: Decided }>(machine, {
      ...listRules,
      commands: ran.commands.map((c) => c.command),
    })
      .then(({ decided }) => live && setDecided(decided))
      // The answers that came with the list stay.
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [machine, ran, rules]);

  const title = <h2 className="m-0 text-md">Commands agents ran</h2>;
  if (problem)
    return (
      <section className="mt-9">
        {title}
        <div role="alert" className={cn(alert, "mt-3 flex items-center gap-3")}>
          <span className="mr-auto">Couldn’t read session logs. {problem}</span>
          <button className={outline} onClick={() => retry(attempt + 1)}>
            Retry
          </button>
        </div>
      </section>
    );
  if (!ran)
    return (
      <section className="mt-9">
        {title}
        <p role="status" className={cn(change, "mt-3")}>
          Reading session logs…
        </p>
      </section>
    );

  const risky = ran.commands.filter((c) => c.why);
  const all = everything || !risky.length;
  const words = query.trim().toLowerCase();
  const list = sortRows(
    (all ? ran.commands : risky)
      .filter((c) => !all || c.command.toLowerCase().includes(words))
      .map((c) => ({ ...c, name: c.command })),
    sort,
    {
      command: (c) => c.command.toLowerCase(),
      why: (c) => c.why ?? "~",
      count: (c) => -c.count,
      last: (c) => -Date.parse(c.last),
    },
  );
  const able = hosts.filter((host) => host.blocks && !host.problem);
  const decision = (c: Command, harness: string) =>
    decided ? decided[c.command]?.[harness] : c.harnesses[harness]?.decision;
  return (
    <section className="mt-9" aria-label="Commands agents ran">
      <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
        <div className="mr-auto">
          {title}
          <p className="m-0 mt-1 text-sm text-muted">
            From the session logs of the last {ran.days} days, by how each
            command starts. Nothing is saved.
          </p>
        </div>
        {all && ran.commands.length > FIRST && (
          <label className={cn(inputBox, "m-0! w-52")}>
            <Search className="size-3.75" />
            <input
              type="search"
              aria-label="Filter commands"
              placeholder="Filter commands"
              className={bareInput}
              value={query}
              onChange={(e) => setQuery(e.target.value)}
            />
          </label>
        )}
        {risky.length > 0 && risky.length < ran.commands.length && (
          <div className={seg} role="group" aria-label="Which commands">
            {[false, true].map((every) => (
              <button
                key={String(every)}
                className={segButton}
                aria-pressed={everything === every}
                onClick={() => {
                  setEverything(every);
                  setLimit(FIRST);
                }}
              >
                {every ? "All" : "Risky"}{" "}
                {(every ? ran.total : risky.length).toLocaleString()}
              </button>
            ))}
          </div>
        )}
      </div>
      {!ran.commands.length ? (
        <p className={placeholder}>
          No commands in the session logs of your harnesses.
        </p>
      ) : (
        <div className="mt-2 overflow-x-auto">
          <div className="min-w-[690px]">
            <div
              style={grid}
              className={cn(gridHeader, "static px-0 max-[1150px]:px-0")}
            >
              {columns.map(([key, label, high]) => (
                <div key={key} className="flex items-center self-stretch">
                  {heading(key, label, high)}
                </div>
              ))}
              <div>In</div>
              <div>
                <span className="sr-only">Rule</span>
              </div>
            </div>
            {list.slice(0, limit).map((c) => {
              const used = Object.keys(c.harnesses);
              const without = able.filter(
                ({ harness }) =>
                  used.includes(harness) && !decision(c, harness),
              );
              const [first] = used.map((h) => decision(c, h)).filter(Boolean);
              return (
                <div
                  key={c.command}
                  style={grid}
                  className={cn(
                    gridRow(true, false),
                    "cursor-default px-0 max-[1150px]:px-0",
                  )}
                >
                  <code
                    className="truncate bg-transparent p-0"
                    title={c.command}
                  >
                    {c.command}
                  </code>
                  <span className="truncate text-muted" title={c.why ?? ""}>
                    {c.why}
                  </span>
                  <span className="tabular-nums">
                    {c.count.toLocaleString()}
                  </span>
                  <span className="text-muted">{ago(c.last, now)}</span>
                  <span className="flex flex-wrap items-center gap-1.5 py-1">
                    {used.map((harness) => (
                      <span
                        key={harness}
                        title={`${harness}: ${c.harnesses[harness].count.toLocaleString()}`}
                      >
                        <HarnessLogo name={harness} />
                        <span className="sr-only">{harness}</span>
                      </span>
                    ))}
                  </span>
                  {first && !without.length ? (
                    <span className="flex items-center justify-end gap-1.5 text-muted">
                      {first === "block" ? (
                        <Ban className="size-3.5" />
                      ) : (
                        <Hand className="size-3.5" />
                      )}
                      {states[first]}
                    </span>
                  ) : (
                    <span className="flex justify-end gap-1.5">
                      {(["block", "ask"] as const).map((choice) => (
                        <button
                          key={choice}
                          className={cn(outline, "min-h-7 px-2 text-xs")}
                          aria-label={
                            choice === "block"
                              ? `Block ${c.command}`
                              : `Ask first about ${c.command}`
                          }
                          onClick={() => set(c.command, choice)}
                        >
                          {choice === "block" ? "Block" : "Ask first"}
                        </button>
                      ))}
                    </span>
                  )}
                </div>
              );
            })}
            {!list.length && (
              <p className={placeholder}>No command has “{query.trim()}”.</p>
            )}
          </div>
        </div>
      )}
      {list.length > limit && (
        <button
          className="mt-2 text-purple"
          onClick={() => setLimit(limit + 100)}
        >
          Show more
        </button>
      )}
    </section>
  );
}
