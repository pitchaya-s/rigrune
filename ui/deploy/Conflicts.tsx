import { displayName } from "../lib/kinds";
import { short } from "../app/navigation";
import { FileDifferences } from "../components/FileDifferences";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import { ResourceIcon } from "../components/resources/ResourceIcon";
import { resolveIcon } from "../components/resources/icons";
import { cn, seg, segButton } from "../components/ui";
import type { Decision } from "../lib/types";
import { conflictKey, type Decisions, type Review } from "./reviews";
import { card } from "./styles";

/** Asks which version stays wherever a different one is already there. */
export function Conflicts({
  review,
  choose,
}: {
  review: Review;
  choose: (decisions: Decisions) => void;
}) {
  const { asked: conflicts, decisions, station } = review;
  if (!conflicts.length) return null;
  const { home, inventory, catalog } = station.data;
  const items = new Map(inventory.items.map((r) => [r.id, r]));
  const open = conflicts.filter((c) => !decisions[conflictKey(c)]);
  return (
    <section className="mt-3" aria-label="Versions to choose between">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3 className="m-0 text-sm text-ink">
          {open.length
            ? open.length === 1
              ? "Choose which version to keep"
              : "Choose which versions to keep"
            : "Your choices"}
          <em>{open.length || conflicts.length}</em>
        </h3>
        {open.length > 1 && open.every((c) => !c.both) && (
          <button
            className="min-h-0 px-2 py-1 text-xs text-purple"
            onClick={() =>
              choose({
                ...decisions,
                ...Object.fromEntries(
                  open.map((c) => [conflictKey(c), "keep" as const]),
                ),
              })
            }
          >
            Keep all existing
          </button>
        )}
      </div>
      {conflicts.map((c) => {
        const id = conflictKey(c);
        const choice = decisions[id];
        const source = items.get(c.id);
        const folder = (path?: string) =>
          path ? short(path, home) : undefined;
        const existing = c.existing ? items.get(c.existing) : undefined;
        const options: [Decision, string][] = c.both
          ? [
              ["keep", "Use " + (folder(existing?.path) ?? "the first")],
              ["replace", "Use " + (folder(source?.path) ?? "the second")],
            ]
          : [
              ["keep", "Keep existing"],
              ["replace", "Replace"],
            ];
        return (
          <article key={id} className={cn(card, "mt-2")} data-conflict={c.name}>
            <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
              <ResourceIcon
                kind={c.kind}
                icon={resolveIcon(source ?? c, catalog)}
              />
              <div className="min-w-0 flex-[1_1_240px]">
                <b className="block text-sm font-medium">{displayName(c)}</b>
                <small className="flex min-w-0 items-center gap-1.5 text-xs">
                  <HarnessLogo
                    name={c.target.harness}
                    className="size-3.5 flex-none"
                  />
                  <span className="truncate" title={c.path}>
                    {c.both
                      ? "Two versions would go to " + short(c.path, home)
                      : "A different version is in " + short(c.path, home)}
                  </span>
                </small>
              </div>
              <div
                className={cn(seg, "max-w-full flex-wrap")}
                role="group"
                aria-label={"Version of " + displayName(c)}
              >
                {options.map(([value, text]) => (
                  <button
                    key={value}
                    className={cn(segButton, "max-w-full")}
                    aria-pressed={choice === value}
                    disabled={value === "replace" && !!c.locked}
                    onClick={() => choose({ ...decisions, [id]: value })}
                  >
                    <span>{text}</span>
                  </button>
                ))}
              </div>
            </div>
            {c.locked && (
              <p className="mt-2 mb-0 text-xs">
                It can't be replaced. {c.locked}
              </p>
            )}
            {!!c.files?.length && (
              <details className="mt-1" open={conflicts.length === 1}>
                <summary className="w-fit text-xs text-purple">
                  {c.both ? "Compare them" : "What replacing would change"}
                </summary>
                <FileDifferences files={c.files} className="max-h-80" />
              </details>
            )}
          </article>
        );
      })}
      {open.length > 0 && !open.every((c) => c.both) && (
        <p className="mt-2 mb-0 text-xs">
          A replaced version moves to History, and Restore puts it back.
        </p>
      )}
    </section>
  );
}
