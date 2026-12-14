import { useId } from "react";
import { cn } from "./ui";

// Two Raidho runes facing inward, drawn as one stroke. The sides are trimmed
// flush so the mitred joins on the staves do not stick out.
export const runePath = "M16.5 52V16L47.5 34L32 48L16.5 34L47.5 16V52";

export function RuneMark({ className }: { className?: string }) {
  const clip = useId();
  return (
    <svg
      className={cn("size-8 text-purple", className)}
      viewBox="9 9 46 46"
      aria-hidden="true"
    >
      <clipPath id={clip}>
        <rect x="14" width="36" height="64" />
      </clipPath>
      <path
        clipPath={`url(#${clip})`}
        d={runePath}
        fill="none"
        stroke="currentColor"
        strokeWidth={5}
        strokeMiterlimit={4}
      />
    </svg>
  );
}
