import { SelectField } from "../components/FilterMenu";
import { cn } from "../components/ui";
import { Meter, panel } from "./UsageComponents";
import {
  defaultPrices,
  group,
  listPrice,
  money,
  type Prices,
  type Row,
} from "./data";

export function Budgets({
  items,
  limit,
  setLimit,
  threshold,
  setThreshold,
  prices,
  setPrices,
  monthly,
  budget,
}: {
  items: Row[];
  limit: number;
  setLimit: (v: number) => void;
  threshold: number;
  setThreshold: (v: number) => void;
  prices: Prices;
  setPrices: (v: Prices) => void;
  monthly?: { priced: number; cost: number };
  budget: number;
}) {
  return (
    <>
      <section className={panel}>
        <h2>Monthly budget</h2>
        <p>
          In-app warnings apply to the current machine scope. Estimates use
          costs the harness records, then the model rates below. They do not
          measure subscription charges or enforce limits.
        </p>
        <div className="grid grid-cols-2 gap-4">
          <label>
            Budget in USD
            <input
              className="mt-1.5"
              type="number"
              min="0"
              placeholder="No budget"
              step="any"
              defaultValue={limit || ""}
              onChange={(e) => setLimit(Math.max(0, Number(e.target.value)))}
            />
          </label>
          <label>
            Warn at
            <SelectField
              className="mt-1.5"
              label="Warn at"
              options={[50, 75, 80, 90, 95, 100].map((v) => ({
                value: String(v),
                label: v + "% of budget or quota",
              }))}
              value={String(threshold)}
              onChange={(v) => setThreshold(Number(v))}
            />
          </label>
        </div>
        {limit > 0 && (
          <>
            <b>
              {monthly?.priced ? money(monthly.cost) : "No priced activity"} /{" "}
              {money(limit)}
            </b>
            <Meter percent={budget} threshold={threshold} />
          </>
        )}
      </section>
      <section className={cn(panel, "mt-4")}>
        <h2>Model rates</h2>
        <p>
          USD per million tokens. Grey figures are public list prices from{" "}
          {defaultPrices.source.split(" ")[0]}, updated {defaultPrices.updated}.
          Enter your own rate to replace one. Models without a rate are left out
          of the estimate.
        </p>
        <div className="grid grid-cols-[2fr_1fr_1fr_1fr] gap-3 text-xs text-muted">
          {["Model", "Input", "Cached input", "Output"].map((v) => (
            <span key={v}>{v}</span>
          ))}
        </div>
        {group(items, (r) => r.model).map(([name]) => {
          const listed = listPrice(name);
          return (
            <div
              key={name}
              className="mt-2 grid grid-cols-[2fr_1fr_1fr_1fr] items-center gap-3"
            >
              <span className="truncate" title={name}>
                {name}
              </span>
              {(["input", "cached", "output"] as const).map((field) => (
                <input
                  type="number"
                  min={0}
                  step="any"
                  placeholder={listed ? String(listed[field]) : "No rate"}
                  aria-label={name + " " + field}
                  key={field}
                  defaultValue={prices[name]?.[field] || ""}
                  onChange={(e) =>
                    setPrices({
                      ...prices,
                      [name]: {
                        ...(listed ?? { input: 0, cached: 0, output: 0 }),
                        ...prices[name],
                        [field]: Math.max(0, Number(e.target.value)),
                      },
                    })
                  }
                />
              ))}
            </div>
          );
        })}
      </section>
    </>
  );
}
