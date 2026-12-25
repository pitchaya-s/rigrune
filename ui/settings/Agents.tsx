import { Check, Copy } from "lucide-react";
import { useState } from "react";
import { Prose } from "../components/Prose";
import { alert, cn, outline } from "../components/ui";
import { waiting } from "../deploy/updates";
import type { Row } from "../deploy/stations";
import { call, checkSnapshot, type Machine } from "../lib/hosts";
import type { Snapshot } from "../lib/types";
import { useHarnesses } from "./preferences";

/** Adds the skill that teaches agents the rigrune command, and shows `run`. */
export function Agents({
  machine,
  snapshot,
  busy,
  setBusy,
  changed,
  deploy,
}: {
  machine: Machine;
  snapshot: Snapshot;
  busy: boolean;
  setBusy: (busy: boolean) => void;
  changed: (snapshot: Snapshot) => void;
  /** Opens the review of these deployments. */
  deploy: (rows: Row[]) => void;
}) {
  const [error, setError] = useState("");
  const [copied, setCopied] = useState(false);
  const { enabled } = useHarnesses(snapshot.harnesses);
  const { guide } = snapshot;
  if (!guide) return <p>Update RigRune on this machine to add the skill.</p>;

  /** What to deploy or update once the library has the skill. */
  function rows(data: Snapshot): Row[] {
    const group = data.guide?.group;
    if (!group) return [];
    const behind = waiting(data, enabled).map((a) => a.target);
    return data.guide!.ready.filter(enabled).flatMap((harness): Row[] => {
      const mine = (t: Row["target"]) =>
        t.group === group && t.harness === harness && t.project === null;
      const there = data.assignments.some((a) => mine(a.target));
      if (there && !behind.some(mine)) return [];
      return [
        {
          station: { machine, data },
          target: { group, harness, project: null },
          action: there ? "refresh" : "enable",
          adopt: false,
        },
      ];
    });
  }
  const ready = guide.ready.filter(enabled);
  const has = snapshot.assignments.filter(
    (a) => a.target.group === guide.group && a.target.project === null,
  ).length;
  const left = rows(snapshot);
  const current = guide.status === "current" && !left.length;

  async function add() {
    setBusy(true);
    setError("");
    try {
      let data = snapshot;
      if (guide!.status !== "current") {
        data = checkSnapshot(
          await call<Snapshot>(machine, { action: "teach" }),
        );
        changed(data);
      }
      const next = rows(data);
      if (next.length) deploy(next);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }
  const group = snapshot.catalog.groups.find((g) => g !== guide.group);
  const command = `rigrune run ${(ready[0] ?? "codex").toLowerCase().replace(" ", "-")} --with ${/^[\w./-]+$/.test(group ?? "") ? group : `"${group ?? "Frontend"}"`}`;
  return (
    <ul className="m-0 list-none divide-y divide-line rounded-xl border border-line p-0">
      <li className="p-4">
        <div className="flex items-start gap-6">
          <div className="min-w-0 flex-1">
            <b className="block">RigRune skill</b>
            <p className="mt-1 mb-0 text-sm leading-relaxed text-muted">
              An ordinary skill that shows your agents how to find, install and
              deploy resources for you, and how to start another harness as a
              subagent. Each harness's own permissions decide what they may do
              without asking. Codex chooses skills by name, so mention RigRune
              there.
            </p>
          </div>
          <button
            className={outline}
            disabled={busy || current || !ready.length}
            onClick={() => void add()}
          >
            {current
              ? "Up to date"
              : guide.status === "outdated" && has
                ? "Review update"
                : "Add skill"}
          </button>
        </div>
        {!ready.length && (
          <p className="mt-2 mb-0 text-sm">
            None of the harnesses you show is set up here.
          </p>
        )}
        {error && (
          <p role="alert" className={cn(alert, "mt-3 mb-0")}>
            <Prose>{error}</Prose>
          </p>
        )}
      </li>
      <li className="p-4">
        <b className="block">Start a harness with a collection</b>
        <p className="mt-1 mb-0 text-sm leading-relaxed text-muted">
          Run this in a terminal to give a harness a collection for one session,
          without deploying it. Your agents can do the same to hand over a task.
        </p>
        <div className="mt-3 flex items-center gap-2 rounded-lg bg-bg py-1 pr-1 pl-3">
          <code className="min-w-0 flex-1 bg-transparent p-0 text-sm wrap-anywhere">
            {command}
          </code>
          <button
            aria-label="Copy command"
            title="Copy command"
            onClick={() =>
              void navigator.clipboard
                ?.writeText(command)
                .then(() => setCopied(true))
                .catch(() => {})
            }
          >
            {copied ? <Check /> : <Copy />}
          </button>
        </div>
      </li>
    </ul>
  );
}
