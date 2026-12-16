import { SelectField } from "../components/FilterMenu";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import { line, placeholder } from "../components/ui";
import { Meter, panel } from "./UsageComponents";
import { compact, group, money, type Prices, type Row, total } from "./data";

const breakdown = {
  Harness: "tool",
  Model: "model",
  Project: "project",
  Machine: "host",
  Session: "session",
  Day: "day",
} as const;

export function UsageSummary({
  items,
  dates,
  tool,
  prices,
  split,
  setSplit,
}: {
  items: Row[];
  dates: string[];
  tool: string;
  prices: Prices;
  split: string;
  setSplit: (value: string) => void;
}) {
  const rows = items.filter(
    (r) => dates.includes(r.day) && (!tool || r.tool === tool),
  );
  const sum = group(rows, () => "all", prices)[0]?.[1];
  const key = breakdown[split as keyof typeof breakdown];
  const groups = group(
    rows,
    (r) => (key === "host" ? r.host || "This computer" : r[key]),
    prices,
  );
  const byTool = group(rows, (r) => r.tool);
  const byDay = new Map(group(rows, (r) => r.day));
  const max = Math.max(1, ...[...byDay.values()].map(total));
  if (!sum)
    return (
      <p className={placeholder}>
        {tool === "Windsurf"
          ? "Windsurf token history is unavailable locally. Check usage in Windsurf."
          : tool === "Cursor"
            ? "No synced Cursor usage found. RigRune reads the local Tokscale usage.json cache."
            : "No recorded usage for this period. Try a longer date range."}
      </p>
    );
  return (
    <>
      <div className="mb-4 grid grid-cols-4 gap-3 max-[950px]:grid-cols-2">
        {[
          [
            "Total tokens",
            compact(total(sum)),
            compact(sum.reasoning) + " reasoning",
          ],
          [
            "Cache reads",
            compact(sum.cached),
            Math.round((sum.cached / Math.max(1, sum.input)) * 100) +
              "% of input",
          ],
          [
            "Sessions",
            String(sum.sessions.size),
            byTool.length + " harness" + (byTool.length === 1 ? "" : "es"),
          ],
          [
            "Estimated cost",
            sum.priced ? money(sum.cost) : "—",
            sum.priced
              ? Math.round((sum.priced / total(sum)) * 100) +
                "% of tokens priced"
              : "Set rates in Budgets",
          ],
        ].map(([label, value, hint]) => (
          <div key={label} className={panel}>
            <small>{label}</small>
            <div
              className="my-1 truncate text-[26px] font-[640] tracking-tight"
              title={value}
            >
              {value}
            </div>
            <small>{hint}</small>
          </div>
        ))}
      </div>
      <div className="grid grid-cols-[minmax(0,1.65fr)_minmax(230px,1fr)] mb-4 gap-4 max-[970px]:grid-cols-1">
        <section className={panel}>
          <div className={line}>
            <h2 className="text-md">Daily tokens</h2>
            <small className="flex items-center gap-2">
              <span className="size-2 rounded-full bg-accent" />
              Input
              <span className="ml-1 size-2 rounded-full bg-[#1ba79e]" />
              Output
            </small>
          </div>
          <div className="mt-5 flex gap-3">
            <div className="flex h-40 flex-col justify-between text-right text-2xs text-muted">
              {[max, max / 2, 0].map((n) => (
                <span key={n}>{compact(n)}</span>
              ))}
            </div>
            <div className="min-w-0 flex-1">
              <div className="relative flex h-40 items-end justify-around gap-1 border-y border-line before:absolute before:inset-x-0 before:top-1/2 before:border-t before:border-dashed before:border-line">
                {dates.map((date) => {
                  const t = byDay.get(date);
                  return (
                    <div
                      key={date}
                      className="relative flex h-full max-w-10 flex-1 flex-col justify-end overflow-hidden hover:bg-bg"
                      title={
                        date +
                        " · " +
                        (t?.input ?? 0).toLocaleString() +
                        " input · " +
                        (t?.output ?? 0).toLocaleString() +
                        " output"
                      }
                    >
                      <div
                        className="rounded-t-sm bg-[#1ba79e]"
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
              <div className="mt-2 flex justify-around gap-1 text-2xs text-muted">
                {dates.map((d, i) => (
                  <span className="relative h-4 max-w-10 flex-1" key={d}>
                    {(dates.length <= 7 || i % 5 === 2) && (
                      <span className="absolute left-1/2 -translate-x-1/2">
                        {d.slice(5).replace("-", "/")}
                      </span>
                    )}
                  </span>
                ))}
              </div>
            </div>
          </div>
        </section>
        <section className={panel}>
          <h2 className="text-md">By harness</h2>
          <div className="max-h-52 overflow-y-auto">
            {byTool.map(([name, t]) => (
              <div key={name} className="mt-5">
                <div className={line}>
                  <div className="flex items-center gap-2 text-sm font-[550]">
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
    </>
  );
}
