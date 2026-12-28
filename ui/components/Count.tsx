/** The size of the list on a page, and how much of it a filter leaves. */
export function Count({
  total,
  shown = total,
  noun,
  named,
}: {
  total: number;
  shown?: number;
  noun: string;
  /** Show the noun, where no title beside the count says it. */
  named?: boolean;
}) {
  // Keep room for the longer text, so typing in a search box beside the count
  // doesn't move the box.
  const name = " " + noun + (total === 1 ? "" : "s");
  const room = `${total} of ${total}`.length + (named ? name.length : 0);
  return (
    <span
      aria-live="polite"
      style={{ minWidth: room + "ch" }}
      className="shrink-0 text-sm text-muted tabular-nums"
    >
      {shown === total ? total : `${shown} of ${total}`}
      <span className={named ? undefined : "sr-only"}>{name}</span>
    </span>
  );
}
