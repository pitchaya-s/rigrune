import { ArrowRight } from "lucide-react";
import { useState } from "react";
import { SelectField } from "../components/FilterMenu";
import { days, ranges, rangeLength } from "./data";

const dayMs = 86400000;
const span = (from: string, through: string) =>
  1 + (Date.parse(through) - Date.parse(from)) / dayMs;

type Interval = { from: string; through: string };

export function useUsageRange(now: number) {
  const [selection, setSelection] = useState<string | Interval>("Last 7 days");
  const [history, setHistory] = useState(31);
  const day = (ago: number) =>
    new Date(now - ago * dayMs).toISOString().slice(0, 10);
  const today = day(0);
  const earliest = day(365);
  const fixed = typeof selection === "object";
  const through = fixed ? selection.through : today;
  const from = fixed ? selection.from : day(rangeLength(selection, now) - 1);
  const count = span(from, through);
  const error =
    !from || !through
      ? "Enter both dates."
      : from < earliest || through < earliest || from > today || through > today
        ? "Choose dates within the last 366 days."
        : from > through
          ? "Start date must be on or before end date."
          : "";
  const dates = error ? [] : days(count, Date.parse(through));
  // Keep the current month's budget and reuse previously loaded history.
  const historyDays = error ? history : Math.max(history, span(from, today));
  const range =
    typeof selection === "string"
      ? selection
      : (through === today &&
          !error &&
          ranges.find((name) => rangeLength(name, now) === count)) ||
        "Custom";

  function select(next: typeof selection) {
    setHistory(historyDays);
    setSelection(next);
  }
  function dateInput(key: keyof Interval, name: string) {
    return (
      <input
        aria-label={name}
        title={name + " (UTC)"}
        type="date"
        required
        className="h-8 min-h-0 w-36 border-0 bg-transparent px-2 py-0 tabular-nums"
        min={earliest}
        max={today}
        value={key === "from" ? from : through}
        onChange={(e) =>
          select({ from, through, [key]: e.currentTarget.value })
        }
      />
    );
  }
  const controls = (
    <div
      role="group"
      aria-label="Usage period"
      className="flex flex-wrap items-center gap-2"
    >
      <SelectField
        label="Date range"
        className="w-36"
        value={range}
        onChange={select}
        options={range === "Custom" ? [...ranges, "Custom"] : ranges}
      />
      <div className="flex h-9 items-center rounded-lg border border-line bg-surface focus-within:border-purple">
        {dateInput("from", "Start date")}
        <ArrowRight aria-hidden className="size-3.5 shrink-0 text-muted" />
        {dateInput("through", "End date")}
      </div>
    </div>
  );
  return { dates, historyDays, controls, error };
}
