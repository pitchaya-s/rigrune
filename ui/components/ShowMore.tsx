import { option } from "./ui";

/** How many rows of a long list are drawn at first, and with each click. */
export const step = 150;

export function ShowMore({
  total,
  shown,
  show,
}: {
  total: number;
  shown: number;
  show: (count: number) => void;
}) {
  const left = total - shown;
  if (left <= 0) return null;
  return (
    <button className={option} onClick={() => show(shown + step)}>
      {left > step ? `Show ${step} more of ${left}` : `Show ${left} more`}
    </button>
  );
}
