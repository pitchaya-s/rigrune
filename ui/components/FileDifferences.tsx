import type { Difference } from "../lib/types";
import { Diff } from "./Diff";
import { cn } from "./ui";

/** Differing files of two versions of one resource. */
export function FileDifferences({
  files,
  className,
}: {
  files: Difference[];
  className?: string;
}) {
  if (!files.length) return <p className="m-0">Nothing to compare as text.</p>;
  return (
    <div
      className={cn(
        "overflow-auto rounded-lg border border-line bg-surface",
        className,
      )}
    >
      {files.map(({ path, before, after, note }) => (
        <section key={path} className="border-b border-line last:border-0">
          {(path || note) && (
            <div className="flex items-baseline gap-3 bg-bg px-2.5 py-1.5 text-xs">
              <b className="min-w-0 font-mono font-medium wrap-anywhere text-ink">
                {path}
              </b>
              <span className="ml-auto shrink-0 text-muted">
                {note ??
                  (before === undefined
                    ? "New file"
                    : after === undefined
                      ? "Removed"
                      : "")}
              </span>
            </div>
          )}
          {!note && (
            <Diff before={before ?? ""} after={after ?? ""} className="py-1" />
          )}
        </section>
      ))}
    </div>
  );
}
