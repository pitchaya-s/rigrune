/** The size of the list on a page, beside the name in its header. */
export function Count({
  total,
  shown = total,
  noun,
}: {
  total: number;
  /** How much of the list a filter leaves. */
  shown?: number;
  noun: string;
}) {
  return (
    <span
      aria-live="polite"
      className="shrink-0 text-sm text-muted tabular-nums @max-[380px]/head:hidden"
    >
      {shown === total ? total : `${shown} of ${total}`}
      <span className="sr-only">{" " + noun + (total === 1 ? "" : "s")}</span>
    </span>
  );
}
