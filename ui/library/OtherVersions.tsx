import { displayName } from "../lib/kinds";
import { useEffect, useState } from "react";
import { ArrowLeftRight, ArrowRight } from "lucide-react";
import { short } from "../app/navigation";
import { Dialog, DialogActions } from "../components/Dialog";
import { FileDifferences } from "../components/FileDifferences";
import { Prose } from "../components/Prose";
import { alert, primary } from "../components/ui";
import { call, checkSnapshot, type Machine } from "../lib/hosts";
import { hasConfigEntry } from "./inspection";
import { place } from "./place";
import type { Difference, Resource, Snapshot } from "../lib/types";

/** The resources that are the same as this one or share its name. */
export function OtherVersions({
  label,
  item,
  others,
  snapshot,
  machine,
  changed,
  show,
}: {
  label: string;
  item: Resource;
  others: Resource[];
  snapshot: Snapshot;
  machine: Machine;
  changed: (snapshot: Snapshot) => void;
  show: (id: string) => void;
}) {
  const [comparing, compare] = useState<[Resource, Resource]>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  async function replace(payload: object) {
    setBusy(true);
    setError("");
    try {
      changed(checkSnapshot(await call<Snapshot>(machine, payload)));
      compare(undefined);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }
  const { variants } = snapshot;
  return (
    <>
      <ul aria-label={label} className="m-0 list-none space-y-2 p-0">
        {others.map((r) => {
          const [left, right] = [variants?.[item.id], variants?.[r.id]];
          // The comparison would show the rest of the hook's settings file too.
          const differs =
            item.kind !== "Hook" && !!left && !!right && left !== right;
          return (
            <li key={r.id}>
              <button
                className="block w-full p-0 text-sm font-normal wrap-anywhere hover:bg-transparent hover:text-purple"
                title={"Show " + r.path}
                onClick={() => show(r.id)}
              >
                {r.name !== item.name && (
                  <span className="mr-1.5 font-medium">{displayName(r)}</span>
                )}
                {place(r, snapshot)}
              </button>
              {differs && (
                <button
                  className="-ml-1.5 min-h-0 px-1.5 py-0.5 text-xs text-purple"
                  onClick={() => {
                    setError("");
                    compare([item, r]);
                  }}
                >
                  Compare
                </button>
              )}
            </li>
          );
        })}
      </ul>
      {comparing && (
        <Dialog
          title={"Compare " + displayName(item)}
          className="w-[min(860px,calc(92vw/var(--ui-scale)))]"
          close={() => compare(undefined)}
          busy={busy}
        >
          {error && (
            <p role="alert" className={alert}>
              <Prose>{error}</Prose>
            </p>
          )}
          <Versions
            items={comparing}
            snapshot={snapshot}
            machine={machine}
            busy={busy}
            swap={() => compare([comparing[1], comparing[0]])}
            replace={(payload) => void replace(payload)}
            close={() => compare(undefined)}
          />
        </Dialog>
      )}
    </>
  );
}

function Versions({
  items,
  snapshot: { home, version },
  machine,
  busy,
  swap,
  replace,
  close,
}: {
  items: [Resource, Resource];
  snapshot: Snapshot;
  machine: Machine;
  busy: boolean;
  swap: () => void;
  /** Applies a reviewed replacement of the first item. */
  replace: (payload: object) => void;
  close: () => void;
}) {
  const [left, right] = items;
  const [files, setFiles] = useState<Difference[]>();
  const [problem, setProblem] = useState("");
  const [plan, setPlan] = useState<object>();
  const [blocked, setBlocked] = useState("");
  // Servers and hooks are entries in settings files. Edit those instead.
  const replaceable = !hasConfigEntry(left.kind);
  useEffect(() => {
    let current = true;
    setPlan(undefined);
    setBlocked("");
    call<{ files: Difference[] }>(machine, {
      action: "compare",
      left: left.id,
      right: right.id,
    }).then(
      (found) => current && setFiles(found.files),
      (e) => current && setProblem(String(e)),
    );
    async function prepare() {
      const { package: pack } = await call<{ package: object }>(machine, {
        action: "export",
        ids: [right.id],
      });
      const payload = {
        action: "replace",
        version,
        ids: [left.id],
        package: pack,
      };
      const { review } = await call<{ review: string }>(machine, payload);
      if (current) setPlan({ ...payload, review });
    }
    if (replaceable) prepare().catch((e) => current && setBlocked(String(e)));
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
        <button className="min-h-0 px-2 py-1 text-muted" onClick={swap}>
          <ArrowLeftRight />
          Swap
        </button>
      </div>
      {problem ? (
        <p role="alert" className={alert}>
          {problem}
        </p>
      ) : files ? (
        <FileDifferences
          files={files}
          className="max-h-[calc(56vh/var(--ui-scale))]"
        />
      ) : (
        <p role="status">Comparing files…</p>
      )}
      {replaceable && (
        <DialogActions
          cancel={close}
          busy={busy}
          note={
            <small className="block pr-3 wrap-anywhere">
              {blocked ? (
                <Prose>{blocked}</Prose>
              ) : (
                `Replacing makes ${short(left.path, home)} the same as the other one. You can undo it in History.`
              )}
            </small>
          }
        >
          <button
            className={primary}
            disabled={!plan || busy}
            onClick={() => plan && replace(plan)}
          >
            Replace
          </button>
        </DialogActions>
      )}
    </>
  );
}
