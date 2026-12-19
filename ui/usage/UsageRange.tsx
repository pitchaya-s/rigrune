import { useState } from "react";
import { outline } from "../components/ui";
import { days, ranges } from "./data";

const dayMs = 86400000;
const customDays = "Custom days";
const customDates = "Custom dates";
export const rangeOptions = [...ranges, customDays, customDates];

export function useUsageRange(now: number) {
  const [range, setRange] = useState("Last 7 days");
  const [count, setCount] = useState(7);
  const today = new Date(now).toISOString().slice(0, 10);
  const earliest = new Date(now - 365 * dayMs).toISOString().slice(0, 10);
  const [interval, setDates] = useState(() => ({
    from: days("Last 7 days", now)[0],
    through: today,
  }));
  const fixed = range === customDates;
  const dates = fixed
    ? days(
        1 + (Date.parse(interval.through) - Date.parse(interval.from)) / dayMs,
        Date.parse(interval.through),
      )
    : days(range === customDays ? count : range, now);
  const lookback = (start: string) =>
    1 + (Date.parse(today) - Date.parse(start)) / dayMs;
  // Include the current month for budgets. Reuse loaded rows when narrowing.
  const [history, setHistory] = useState(31);
  const historyDays = Math.max(history, lookback(dates[0]));
  function select(value: string) {
    setHistory(historyDays);
    setRange(value);
    if (value === customDays) setCount(dates.length);
    if (value === customDates)
      setDates({ from: dates[0], through: dates[dates.length - 1] });
  }
  const editor = (fixed || range === customDays) && (
    <form
      key={range}
      className="mb-5 flex flex-wrap items-end justify-end gap-3 text-sm"
      onSubmit={(event) => {
        event.preventDefault();
        const form = new FormData(event.currentTarget);
        setHistory(historyDays);
        if (fixed)
          setDates({
            from: String(form.get("from")),
            through: String(form.get("through")),
          });
        else setCount(Number(form.get("count")));
      }}
    >
      <small className="mr-auto self-center">
        {dates[0]} – {dates[dates.length - 1]} UTC
      </small>
      {fixed ? (
        <DateInputs earliest={earliest} today={today} {...interval} />
      ) : (
        <label>
          Last N days (1–366)
          <input
            className="mt-1 block"
            type="number"
            name="count"
            required
            min={1}
            max={366}
            defaultValue={count}
          />
        </label>
      )}
      <button className={outline} type="submit">
        Apply range
      </button>
    </form>
  );
  return { range, select, dates, historyDays, editor };
}

function DateInputs({
  earliest,
  today,
  from,
  through,
}: {
  earliest: string;
  today: string;
  from: string;
  through: string;
}) {
  const [start, setStart] = useState(from);
  return (
    <>
      <label>
        Start date
        <input
          className="mt-1 block"
          type="date"
          name="from"
          required
          min={earliest}
          max={today}
          defaultValue={from}
          onChange={(e) => setStart(e.currentTarget.value)}
        />
      </label>
      <label>
        End date
        <input
          className="mt-1 block"
          type="date"
          name="through"
          required
          min={start || earliest}
          max={today}
          defaultValue={through}
        />
      </label>
    </>
  );
}
