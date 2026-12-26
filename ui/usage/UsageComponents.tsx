import { when } from "../lib/when";
import { LayoutGrid } from "lucide-react";
import { FilterMenu } from "../components/FilterMenu";
import { HarnessLogo, HarnessLogos } from "../components/harnesses/HarnessLogo";
import { cn, line } from "../components/ui";
import { duration, limitName, type Account } from "./data";

export function HarnessFilter({
  label,
  harnesses,
  value,
  onChange,
}: {
  label: string;
  harnesses: string[];
  value: string[];
  onChange: (names: string[]) => void;
}) {
  const all = value.length === 0;
  // Keep the list order, and any choice the list no longer offers.
  const chosen = [
    ...harnesses.filter((name) => value.includes(name)),
    ...value.filter((name) => !harnesses.includes(name)),
  ];
  function toggle(name: string) {
    if (!name) onChange([]);
    else if (value.includes(name))
      onChange(value.filter((item) => item !== name));
    else onChange([...value, name]);
  }
  return (
    <FilterMenu
      field
      label={label}
      className="w-44"
      value=""
      selected={all ? [""] : value}
      caption={
        all ? (
          <span className="flex items-center gap-2">
            <LayoutGrid className="text-muted" />
            All harnesses
          </span>
        ) : chosen.length === 1 ? (
          <span className="flex items-center gap-2">
            <HarnessLogo name={chosen[0]} />
            <span className="truncate">{chosen[0]}</span>
          </span>
        ) : (
          <HarnessLogos names={chosen} max={6} />
        )
      }
      onChange={toggle}
      options={[
        {
          value: "",
          label: "All harnesses",
          icon: <LayoutGrid className="size-4 text-muted" />,
        },
        ...harnesses.map((name) => ({
          value: name,
          label: name,
          icon: <HarnessLogo name={name} className="flex-none! text-ink" />,
        })),
      ]}
    />
  );
}

export const panel =
  "rounded-2xl border border-line bg-surface p-5 shadow-xs min-w-0";
export function Meter({
  percent,
  threshold,
}: {
  percent: number;
  threshold?: number;
}) {
  return (
    <div className="mt-2 h-2 overflow-hidden rounded-full bg-bg">
      <div
        style={{ width: Math.max(0, Math.min(percent, 100)) + "%" }}
        className={cn(
          "h-full rounded-full bg-accent motion-full:animate-meter-fill motion-full:transition-[width] motion-full:duration-500",
          threshold !== undefined && percent >= threshold && "bg-warn",
          threshold !== undefined && percent >= 100 && "bg-danger",
        )}
      />
    </div>
  );
}
export function Limits({
  a,
  now,
  threshold,
}: {
  a: Account;
  now: number;
  threshold: number;
}) {
  return (
    <>
      {a.limits?.map((v, i) => {
        const left = Math.ceil(((v.reset ?? 0) * 1000 - now) / 60000);
        return (
          <div className="mt-4" key={i}>
            <div className={line}>
              <b className="text-sm">
                {v.label ??
                  (limitName(v) || (i ? "Secondary" : "Primary")) + " limit"}
              </b>
              <span className="text-sm tabular-nums whitespace-nowrap">
                {v.percent}% used
              </span>
            </div>
            <Meter percent={v.percent} threshold={threshold} />
            <small
              className="mt-1.5 block"
              title={
                v.reset
                  ? `Resets ${when(v.reset)}` +
                    (v.runsOut || v.projected
                      ? ". The estimate goes by your use since this window started."
                      : "")
                  : undefined
              }
            >
              {v.detail && v.detail + ". "}
              {!v.reset
                ? (v.resetLabel ?? "Reset unknown")
                : left <= 0
                  ? "Reset due. Refresh to check"
                  : "Resets in " + duration(left)}
              {left > 0 &&
                (v.runsOut
                  ? `. Runs out in about ${duration(Math.max(1, Math.ceil((v.runsOut * 1000 - now) / 60000)))}`
                  : v.projected
                    ? `. About ${v.projected}% used by then`
                    : "")}
            </small>
          </div>
        );
      })}
    </>
  );
}
