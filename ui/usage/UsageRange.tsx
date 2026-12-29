import { useState } from "react";
import { DateRangePicker } from "../components/DateRangePicker";
import { FilterMenu } from "../components/FilterMenu";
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
  // The picker keeps dates in order. A range can still age out over days.
  const error =
    from < earliest || through > today
      ? "Choose dates within the last 366 days."
      : "";
  const dates = error ? [] : days(count, Date.parse(through));
  // Keep the current month's budget and reuse previously loaded history.
  const historyDays = error ? history : Math.max(history, span(from, today));
  // Edited dates show the preset they match, or Custom.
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
  const controls = (
    <div
      role="group"
      aria-label="Usage period"
      className="flex flex-wrap items-center gap-1"
    >
      <FilterMenu
        label="Date range"
        value={range}
        onChange={select}
        options={(range === "Custom" ? [...ranges, "Custom"] : ranges).map(
          (value) => ({ value, label: value }),
        )}
      />
      <DateRangePicker
        label="Usage dates"
        from={from}
        through={through}
        min={earliest}
        max={today}
        onChange={(from, through) => select({ from, through })}
      />
    </div>
  );
  return { dates, historyDays, controls, error };
}
