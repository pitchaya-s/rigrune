import { ChevronRight, FolderGit2, RefreshCw } from "lucide-react";
import { useState } from "react";
import {
  alert,
  change,
  cn,
  line,
  option,
  outline,
  placeholder,
} from "../components/ui";
import { call, type Machine } from "../lib/hosts";
import type { Difference, Snapshot } from "../lib/types";

export type Import = Snapshot["imports"][number];
export type Update = { revision: string; differences: Difference[] };
type Result = Update | "checking" | { error: string };

const repository = (entry: Import) => entry.origin!.split("@")[0];
export const latest = (machine: Machine, entry: Import) =>
  call<Update>(machine, {
    action: "browse",
    repo: repository(entry),
    paths: entry.paths,
    source: entry.path,
  });

/** What an import holds, such as "skill-creator" or "skill-creator and 2 more". */
function contents({ paths, origin }: Import) {
  const [first, ...rest] = paths.map((path) =>
    path === "." ? origin!.split("@")[0].split("/")[1] : path.split("/").at(-1),
  );
  return rest.length ? `${first} and ${rest.length} more` : first;
}

/** GitHub imports, and which of them have newer files. */
export function Updates({
  machine,
  snapshot,
  review,
}: {
  machine: Machine;
  snapshot: Snapshot;
  review: (entry: Import, update?: Update) => void;
}) {
  const [results, setResults] = useState<Record<string, Result>>({});
  const imports = snapshot.imports.filter(
    (r) => r.paths.length && r.origin?.includes("@"),
  );
  const checking = Object.values(results).includes("checking");
  async function check() {
    const set = (path: string, result: Result) =>
      setResults((prev) => ({ ...prev, [path]: result }));
    setResults(Object.fromEntries(imports.map((r) => [r.path, "checking"])));
    // One at a time, so a repository's files download once.
    for (const entry of imports)
      set(
        entry.path,
        await latest(machine, entry).catch((e) => ({
          error: String(e).replace(/^(Error: )+/, ""),
        })),
      );
  }
  if (!imports.length)
    return (
      <p className={cn(change, placeholder)}>
        Nothing here was installed from GitHub yet. What you install from Browse
        or GitHub appears here when you want to update it.
      </p>
    );
  return (
    <>
      <div className={cn(line, "mb-3")}>
        <p className="m-0">
          Resources installed from GitHub stay at the commit you installed.
        </p>
        <button
          className={cn(outline, "shrink-0")}
          disabled={checking}
          onClick={() => void check()}
        >
          <RefreshCw className={checking ? "animate-spin" : undefined} />
          {checking ? "Checking…" : "Check for updates"}
        </button>
      </div>
      {imports.map((entry) => {
        const result = results[entry.path];
        const failed = typeof result === "object" && "error" in result;
        const update =
          typeof result === "object" && "revision" in result
            ? result
            : undefined;
        const n = update?.differences.length ?? 0;
        return (
          <div key={entry.path}>
            <button className={option} onClick={() => review(entry, update)}>
              <FolderGit2 />
              <div className="min-w-0">
                <b className="font-medium">{contents(entry)}</b>
                <small className="mt-0.5 block">
                  {repository(entry)} at{" "}
                  {entry.origin!.split("@")[1].slice(0, 8)}
                  {entry.group && `, in ${entry.group}`}
                </small>
              </div>
              <span
                className={cn(
                  "ml-auto shrink-0 text-sm text-muted",
                  n > 0 && "font-medium text-warn",
                )}
              >
                {result === "checking"
                  ? "Checking…"
                  : update &&
                    (n === 0
                      ? "Up to date"
                      : n === 1
                        ? "1 file changed"
                        : n + " files changed")}
              </span>
              <ChevronRight className="shrink-0 text-muted" />
            </button>
            {failed && (
              <p role="alert" className={cn(alert, "my-1.5")}>
                {result.error}
              </p>
            )}
          </div>
        );
      })}
    </>
  );
}
