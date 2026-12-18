import { LayoutGrid } from "lucide-react";
import { SelectField } from "../components/FilterMenu";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import { cn, line } from "../components/ui";
import type { Account } from "./data";

export function HarnessFilter({
  label,
  harnesses,
  value,
  onChange,
}: {
  label: string;
  harnesses: string[];
  value: string;
  onChange: (name: string) => void;
}) {
  return (
    <SelectField
      label={label}
      className="w-44"
      value={value}
      onChange={onChange}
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
function duration(minutes: number) {
  return minutes >= 1440
    ? minutes % 1440 === 0
      ? minutes / 1440 + "d"
      : Math.floor(minutes / 1440) +
        "d " +
        Math.floor((minutes % 1440) / 60) +
        "h"
    : minutes >= 60
      ? Math.floor(minutes / 60) +
        "h " +
        (minutes % 60 ? (minutes % 60) + "m" : "")
      : minutes + "m";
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
                  (v.minutes
                    ? duration(v.minutes)
                    : i
                      ? "Secondary"
                      : "Primary") + " limit"}
              </b>
              <span className="text-sm tabular-nums whitespace-nowrap">
                {v.percent}% used
              </span>
            </div>
            <Meter percent={v.percent} threshold={threshold} />
            <small
              className="mt-1.5 block"
              title={
                v.reset ? new Date(v.reset * 1000).toLocaleString() : undefined
              }
            >
              {v.detail && v.detail + " · "}
              {!v.reset
                ? (v.resetLabel ?? "Reset unknown")
                : left <= 0
                  ? "Reset due · Refresh to check"
                  : "Resets in " + duration(left)}
            </small>
          </div>
        );
      })}
    </>
  );
}
