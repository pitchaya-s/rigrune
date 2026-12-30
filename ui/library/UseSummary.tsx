import type { Resource } from "../lib/types";
import { useNow } from "../lib/now";
import { ago, listNames, tokenCount, type Activity } from "./activity";

const list = new Intl.ListFormat("en");

/** Recent use of one resource, and what it adds to every session. */
export function UseSummary({
  item,
  activity,
}: {
  item: Resource;
  activity?: Activity;
}) {
  const now = useNow();
  const entry = activity?.items[item.id];
  if (!activity || !entry) return null;
  const uses = Object.entries(entry.uses ?? {});
  const tokens = Object.values(entry.tokens ?? {});
  const least = Math.min(...tokens);
  const most = Math.max(...tokens);
  const lines = [
    uses.length
      ? `In the last ${activity.days} days, used ${list.format(uses.map(([name, n]) => `${n === 1 ? "once" : n + " times"} by ${name}`))}, most recently ${ago(entry.last!, now).toLowerCase()}.`
      : entry.unused
        ? `No recorded use by ${listNames(entry.unused)} in the last ${activity.days} days.`
        : "",
    tokens.length
      ? `Adds about ${least === most ? tokenCount(most) : tokenCount(least) + " to " + tokenCount(most)} tokens to every session.`
      : "",
  ].filter(Boolean);
  return (
    <>
      <h3>Use</h3>
      {lines.map((line) => (
        <p key={line} className="mt-0 mb-1 text-ink">
          {line}
        </p>
      ))}
    </>
  );
}
