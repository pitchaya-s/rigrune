/** The size of the list on a page, and how much of it a filter leaves. */
export function Count({
  total,
  shown = total,
  noun,
}: {
  total: number;
  shown?: number;
  noun: string;
}) {
  // Keep room for the longer text, so typing in a search box beside the count
  // doesn't move the box.
  const room = `${total} of ${total}`.length;
  return (
    <span
      aria-live="polite"
      style={{ minWidth: room + "ch" }}
      className="shrink-0 text-sm text-muted tabular-nums"
    >
      {shown === total ? total : `${shown} of ${total}`}
      <span className="sr-only">
        {" "}
        {noun}
        {total === 1 ? "" : "s"}
      </span>
    </span>
  );
}
