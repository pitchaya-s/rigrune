import { when } from "../lib/when";
import { Filter } from "../components/FilterMenu";
import { HarnessLogo, HarnessLogos } from "../components/harnesses/HarnessLogo";
import { cn, line } from "../components/ui";
import { toggle } from "../lib/types";
import { duration, limitName, type Account } from "./data";

export function HarnessFilter({
  harnesses,
  value,
  onChange,
}: {
  harnesses: string[];
  value: string[];
  onChange: (names: string[]) => void;
}) {
  // Keep the list order, and any choice the list no longer offers.
  const chosen = [
    ...harnesses.filter((name) => value.includes(name)),
    ...value.filter((name) => !harnesses.includes(name)),
  ];
  return (
    <Filter
      name="Harness"
      label="Filter by harness"
      selected={chosen}
      captionIcon
      caption={
        chosen.length === 1 ? (
          <span className="flex items-center gap-1.75">
            <HarnessLogo name={chosen[0]} />
            {chosen[0]}
          </span>
        ) : (
          <HarnessLogos names={chosen} max={6} />
        )
      }
      options={[
        { value: "", label: "All harnesses" },
        ...harnesses.map((name) => ({
          value: name,
          label: name,
          icon: <HarnessLogo name={name} />,
        })),
      ]}
      onChange={(name) => onChange(name ? toggle(chosen, name) : [])}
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
                  ? `Resets ${when(v.reset, new Date(now))}` +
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
