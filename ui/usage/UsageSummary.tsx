import { SelectField } from "../components/FilterMenu";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import { useStored } from "../lib/stored";
import { cn, line, placeholder, seg, segButton } from "../components/ui";
import { Meter, panel } from "./UsageComponents";
import { compact, group, money, type Prices, type Row, total } from "./data";

const intervals = ["Daily", "Weekly"] as const;
type Interval = (typeof intervals)[number];

const breakdown = {
  Harness: "tool",
  Model: "model",
  Project: "project",
  Machine: "host",
  Session: "session",
  Day: "day",
} as const;

/** "Dec 17". Days are in UTC, so they never shift with the time zone. */
const day = (date: string) =>
  new Date(date + "T00:00Z").toLocaleDateString(undefined, {
    month: "short",
    day: "numeric",
    timeZone: "UTC",
  });

/** The top of the chart: a round number that also halves into one. */
function roundUp(n: number) {
  const unit = 10 ** Math.floor(Math.log10(n));
  return [1, 2, 3, 4, 5, 6, 8, 10].find((step) => step * unit >= n)! * unit;
}

export function UsageSummary({
  items,
  dates,
  harnesses,
  prices,
  split,
  setSplit,
}: {
  items: Row[];
  dates: string[];
  harnesses: string[];
  prices: Prices;
  split: string;
  setSplit: (value: string) => void;
}) {
  const selected = new Set(dates);
  const rows = items.filter(
    (r) =>
      selected.has(r.day) && (!harnesses.length || harnesses.includes(r.tool)),
  );
  const sum = group(rows, () => "all", prices)[0]?.[1];
  const key = breakdown[split as keyof typeof breakdown];
  const groups = group(
    rows,
    (r) => (key === "host" ? r.host || "This computer" : r[key]),
    prices,
  );
  const byTool = group(rows, (r) => r.tool);
  const [interval, setChartInterval] = useStored<Interval>(
    "usage:interval",
    "Daily",
    (value): value is Interval => value === "Daily" || value === "Weekly",
  );
  const step = interval === "Weekly" ? 7 : 1;
  const periods = dates.filter((_, i) => i % step === 0);
  const starts = new Map(
    dates.map((day, i) => [day, periods[Math.floor(i / step)]]),
  );
  const byPeriod = new Map(group(rows, (r) => starts.get(r.day)!));
  const gap =
    periods.length > 160 ? "gap-0" : periods.length > 54 ? "gap-px" : "gap-1";
  const stride = periods.length <= 7 ? 1 : Math.ceil(periods.length / 6);
  const max = roundUp(Math.max(1, ...[...byPeriod.values()].map(total)));
  if (!sum)
    return (
      <p className={placeholder}>
        {harnesses.length === 1 && harnesses[0] === "Cursor"
          ? "No synced Cursor usage found. RigRune reads the local Tokscale usage.json cache."
          : "No recorded usage for this period. RigRune reads the session logs that harnesses keep. Try a longer date range."}
      </p>
    );
  return (
    <div className="@container">
      {/* One readout strip rather than a row of stat cards. */}
      <dl className="mb-4 grid grid-cols-4 rounded-lg border border-line @max-[660px]:grid-cols-2">
        {[
          [
            "Total tokens",
            compact(total(sum)),
            "tokens",
            compact(sum.input) + " input, " + compact(sum.output) + " output",
          ],
          [
            "Cache reads",
            compact(sum.cached),
            "from cache",
            Math.round((sum.cached / Math.max(1, sum.input)) * 100) +
              "% of input",
          ],
          [
            "Sessions",
            String(sum.sessions.size),
            sum.sessions.size === 1 ? "session" : "sessions",
            "in " +
              byTool.length +
              " harness" +
              (byTool.length === 1 ? "" : "es"),
          ],
          sum.priced
            ? [
                "Estimated cost",
                money(sum.cost),
                "estimated",
                Math.round((sum.priced / total(sum)) * 100) +
                  "% of tokens priced",
              ]
            : [
                "Estimated cost",
                "",
                "No cost estimate",
                "Set rates in Budgets",
              ],
        ].map(([label, value, unit, hint]) => (
          <div
            key={label}
            className="min-w-0 border-line px-4 py-3 not-first:border-l @max-[660px]:nth-3:border-l-0 @max-[660px]:nth-[n+3]:border-t"
          >
            <dt className="sr-only">{label}</dt>
            <dd
              className="m-0 flex items-baseline gap-1.5 truncate"
              title={value}
            >
              {value && (
                <span className="text-lg font-semibold tabular-nums">
                  {value}
                </span>
              )}
              <span
                className={
                  value ? "text-sm text-muted" : "text-md font-semibold"
                }
              >
                {unit}
              </span>
            </dd>
            <dd className="m-0 mt-0.5">
              <small>{hint}</small>
            </dd>
          </div>
        ))}
      </dl>
      <div
        className={cn(
          "mb-4 grid gap-4",
          // One harness would only repeat the total.
          byTool.length > 1 &&
            "grid-cols-[minmax(0,1.65fr)_minmax(230px,1fr)] @max-[680px]:grid-cols-1",
        )}
      >
        <section className={panel}>
          <div className="flex flex-wrap items-center gap-3">
            <h2 className="text-md">Token usage</h2>
            <small className="mr-auto flex items-center gap-2">
              <span className="size-2 rounded-full bg-accent" />
              Input
              <span className="ml-1 size-2 rounded-full bg-[#4f74b8] dark:bg-[#8fb0ea]" />
              Output
            </small>
            <div role="group" aria-label="Chart interval" className={seg}>
              {intervals.map((option) => (
                <button
                  key={option}
                  className={segButton}
                  aria-pressed={interval === option}
                  onClick={() => setChartInterval(option)}
                >
                  {option}
                </button>
              ))}
            </div>
          </div>
          <div className="mt-4 flex gap-3">
            <div className="flex h-40 flex-col justify-between text-right text-2xs text-muted">
              {[max, max / 2, 0].map((n) => (
                <span key={n}>{compact(n)}</span>
              ))}
            </div>
            <div className="min-w-0 flex-1">
              <div
                className={cn(
                  gap,
                  "relative flex h-40 items-end justify-around border-y border-line before:absolute before:inset-x-0 before:top-1/2 before:border-t before:border-dashed before:border-line",
                )}
              >
                {periods.map((date, i) => {
                  const t = byPeriod.get(date);
                  const end = dates[Math.min((i + 1) * step, dates.length) - 1];
                  return (
                    <div
                      key={date}
                      className="relative flex h-full max-w-10 flex-1 flex-col justify-end overflow-hidden hover:bg-bg"
                      title={
                        (date === end
                          ? day(date)
                          : day(date) + " to " + day(end)) +
                        ": " +
                        (t?.input ?? 0).toLocaleString() +
                        " input, " +
                        (t?.output ?? 0).toLocaleString() +
                        " output"
                      }
                    >
                      <div
                        className="rounded-t-sm bg-[#4f74b8] dark:bg-[#8fb0ea]"
                        style={{
                          height: ((t?.output ?? 0) / max) * 100 + "%",
                          minHeight: t?.output ? 2 : 0,
                        }}
                      />
                      <div
                        className="bg-accent"
                        style={{
                          height: ((t?.input ?? 0) / max) * 100 + "%",
                        }}
                      />
                    </div>
                  );
                })}
              </div>
              <div
                className={cn(
                  gap,
                  "mt-2 flex justify-around text-2xs text-muted",
                )}
              >
                {periods.map((d, i) => (
                  <span className="relative h-4 max-w-10 flex-1" key={d}>
                    {i % stride === Math.floor(stride / 2) && (
                      <span className="absolute left-1/2 -translate-x-1/2 whitespace-nowrap">
                        {day(d)}
                      </span>
                    )}
                  </span>
                ))}
              </div>
            </div>
          </div>
        </section>
        {byTool.length > 1 && (
          <section className={panel}>
            <h2 className="text-md">By harness</h2>
            <div className="max-h-52 overflow-y-auto">
              {byTool.map(([name, t]) => (
                <div key={name} className="mt-5">
                  <div className={line}>
                    <div className="flex items-center gap-2 text-sm font-medium">
                      <HarnessLogo name={name} />
                      {name}
                    </div>
                    <small>{compact(total(t))}</small>
                  </div>
                  <Meter percent={(total(t) / total(sum)) * 100} />
                </div>
              ))}
            </div>
          </section>
        )}
      </div>
      <section className={panel}>
        <div className={line}>
          <h2 className="text-md">Token breakdown</h2>
          <SelectField
            className="w-40"
            label="Group by"
            value={split}
            onChange={setSplit}
            options={Object.keys(breakdown)}
          />
        </div>
        <div className="overflow-auto">
          <table className="mt-4 w-full border-collapse text-right text-sm whitespace-nowrap tabular-nums">
            <thead>
              <tr>
                {[
                  split,
                  "Sessions",
                  "Input",
                  "Cached",
                  "Output",
                  "Reasoning",
                  "Total",
                  "Est. cost",
                ].map((h) => (
                  <th
                    key={h}
                    className="px-2 py-3 text-xs text-muted first:text-left"
                  >
                    {h}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {groups.map(([name, t]) => (
                <tr key={name} className="border-t border-line hover:bg-bg">
                  <td
                    className="max-w-60 truncate p-2.5 text-left"
                    title={name}
                  >
                    {name}
                  </td>
                  {[
                    t.sessions.size,
                    t.input,
                    t.cached,
                    t.output,
                    t.reasoning,
                    total(t),
                  ].map((v, i) => (
                    <td key={i} className="p-2">
                      {v.toLocaleString()}
                    </td>
                  ))}
                  <td className="p-2">{t.priced ? money(t.cost) : "—"}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </section>
    </div>
  );
}
