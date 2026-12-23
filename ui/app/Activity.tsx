import { type Modal, short } from "./navigation";
import { type Snapshot } from "../lib/types";
import { when } from "../lib/when";
import { change, cn, outline, placeholder, state } from "../components/ui";

export function Activity({
  snapshot,
  modal,
  host,
  busy,
  load,
  setModal,
}: {
  snapshot: Snapshot;
  modal: Modal;
  host: string;
  busy: boolean;
  load: (payload: object, after?: () => void) => void;
  setModal: (m?: Modal) => void;
}) {
  const undo = snapshot.history?.restore;
  // The last change has its own section above the list.
  const { events } = snapshot.history;
  const last = events[0]?.id === undo?.id ? events[0] : undefined;
  const earlier = last ? events.slice(1) : events;
  const {
    inventory: { warnings },
  } = snapshot;
  return (
    <>
      {modal === "history" && (
        <>
          {host !== "This computer" && (
            <p className="mx-0 -mt-1.5 mb-0">On {host}</p>
          )}
          {undo ? (
            <>
              <h3>
                {snapshot.history.pending
                  ? "Interrupted operation"
                  : "Last change"}
              </h3>
              <p className="text-ink">
                {undo.title}
                {last && (
                  <small className="mt-0.5 block first-letter:uppercase">
                    {when(last.time)}
                  </small>
                )}
              </p>
              {undo.paths.map((path) => (
                <code key={path} title={path}>
                  {short(path, snapshot.home)}
                </code>
              ))}
              <p>
                Restoring puts back what was here before. It stops if any of
                these files has changed since.
              </p>
              <button
                className={cn(outline, "mt-3.5")}
                disabled={busy}
                onClick={() =>
                  load({ action: "restore", id: undo.id }, () =>
                    setModal(undefined),
                  )
                }
              >
                Restore
              </button>
            </>
          ) : (
            <p className={cn(change, placeholder)}>No changes to restore.</p>
          )}
          {earlier.length > 0 && (
            <h3>{undo ? "Earlier" : "Recent activity"}</h3>
          )}
          <ol className="m-0 list-none p-0">
            {earlier.map((e, i) => (
              <li
                key={i}
                className="flex items-start gap-2.5 border-t border-line py-2.25 text-sm leading-[1.45] wrap-anywhere"
              >
                <div className="min-w-0 flex-1">
                  {e.title}
                  <small className="mt-0.5 block first-letter:uppercase">
                    {when(e.time)}
                  </small>
                </div>
                {e.status !== "Applied" && (
                  <span
                    className={cn(
                      state(e.status.toLowerCase()),
                      "mt-px flex-none",
                    )}
                  >
                    {e.status}
                  </span>
                )}
              </li>
            ))}
          </ol>
        </>
      )}
      {modal === "issues" && (
        <>
          {!warnings.length && (
            <p className={cn(change, placeholder)}>
              No problems reported in the checked locations.
            </p>
          )}
          <ul className="m-0 list-none p-0">
            {warnings.map((w, i) => (
              <li
                key={i}
                className="mb-1.5 rounded-lg bg-warn-bg px-3 py-2.25 text-sm leading-normal wrap-anywhere text-warn"
              >
                {w}
              </li>
            ))}
          </ul>
        </>
      )}
    </>
  );
}
