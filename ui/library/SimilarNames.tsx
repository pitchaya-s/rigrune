import { kindName } from "../lib/kinds";
import { useEffect, useState } from "react";
import { ArrowRight } from "lucide-react";
import { short } from "../app/navigation";
import { Dialog } from "../components/Dialog";
import { FileDifferences } from "../components/FileDifferences";
import { alert, cn, state } from "../components/ui";
import { call, type Machine } from "../lib/hosts";
import type { Difference, Resource, Snapshot } from "../lib/types";

/** Whether two resources that share a name also share their contents. */
export function likeness(
  { variants }: Snapshot,
  a: string,
  b: string,
): "Identical" | "Different" | undefined {
  const [left, right] = [variants?.[a], variants?.[b]];
  if (!left || !right) return;
  return left === right ? "Identical" : "Different";
}

export function Likeness({ value }: { value: "Identical" | "Different" }) {
  return (
    <span
      className={cn(
        state(value === "Identical" ? "in-sync" : "different"),
        "h-5 px-1.5 text-2xs",
      )}
    >
      {value}
    </span>
  );
}

/** The other resources with this name, and how each one differs. */
export function SimilarNames({
  item,
  others,
  snapshot,
  machine,
  show,
}: {
  item: Resource;
  others: Resource[];
  snapshot: Snapshot;
  machine: Machine;
  show: (id: string) => void;
}) {
  const [comparing, compare] = useState<Resource>();
  const { home } = snapshot;
  return (
    <>
      <ul aria-label="Similar names" className="m-0 list-none space-y-2 p-0">
        {others.map((r) => {
          const like = likeness(snapshot, item.id, r.id);
          return (
            <li key={r.id}>
              <button
                className="block w-full p-0 text-sm font-normal wrap-anywhere hover:bg-transparent hover:text-purple"
                title={"Show " + r.path}
                onClick={() => show(r.id)}
              >
                {short(r.path, home)}
              </button>
              <div className="flex min-h-6 items-center gap-2">
                {like ? (
                  <Likeness value={like} />
                ) : (
                  <small>{kindName(r.kind)}</small>
                )}
                {like === "Different" && (
                  <button
                    className="min-h-0 px-1.5 py-0.5 text-xs text-purple"
                    onClick={() => compare(r)}
                  >
                    Compare
                  </button>
                )}
              </div>
            </li>
          );
        })}
      </ul>
      {comparing && (
        <Dialog
          title={"Compare " + item.name}
          className="w-[min(860px,calc(92vw/var(--ui-scale)))]"
          close={() => compare(undefined)}
        >
          <Versions
            left={item}
            right={comparing}
            home={home}
            machine={machine}
          />
        </Dialog>
      )}
    </>
  );
}

function Versions({
  left,
  right,
  home,
  machine,
}: {
  left: Resource;
  right: Resource;
  home: string;
  machine: Machine;
}) {
  const [files, setFiles] = useState<Difference[]>();
  const [problem, setProblem] = useState("");
  useEffect(() => {
    let current = true;
    call<{ files: Difference[] }>(machine, {
      action: "compare",
      left: left.id,
      right: right.id,
    }).then(
      (found) => current && setFiles(found.files),
      (e) => current && setProblem(String(e)),
    );
    return () => {
      current = false;
    };
  }, [left.id, right.id]);
  return (
    <>
      <div className="mt-1 mb-3 flex flex-wrap items-center gap-x-2.5 gap-y-1 text-sm">
        <code className="rounded-md bg-removed-bg px-2 py-1 text-removed">
          {short(left.path, home)}
        </code>
        <ArrowRight className="size-3.75 text-muted" aria-label="to" />
        <code className="rounded-md bg-added-bg px-2 py-1 text-added">
          {short(right.path, home)}
        </code>
      </div>
      {problem ? (
        <p role="alert" className={alert}>
          {problem}
        </p>
      ) : files ? (
        <FileDifferences
          files={files}
          className="max-h-[calc(62vh/var(--ui-scale))]"
        />
      ) : (
        <p role="status">Comparing files…</p>
      )}
    </>
  );
}
