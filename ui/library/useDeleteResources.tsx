import { displayName } from "../lib/kinds";
import { useState } from "react";
import type { LibraryWorkspace } from "../app/useLibraryWorkspace";
import { short } from "../app/navigation";
import { Dialog, DialogActions } from "../components/Dialog";
import { dangerous } from "../components/ui";
import type { Plan } from "../lib/types";
import { usePreferences } from "../settings/preferences";
import { UndoNotice } from "./UndoNotice";

type Deletion = {
  action: "deleteresources";
  ids: string[];
  version: number;
  review: string;
};

export function useDeleteResources(model: LibraryWorkspace) {
  const {
    snapshot,
    host,
    editor,
    selection,
    library: { busy, setBusy, setProblem, request, load },
  } = model;
  const {
    confirmDelete: [confirm, setConfirm],
  } = usePreferences();
  const [pending, setPending] = useState<Deletion>();
  /** Links to them, which the deletion removes too. */
  const [links, setLinks] = useState<string[]>([]);
  const [skip, setSkip] = useState(false);
  const [deleted, setDeleted] = useState<Deletion>();
  const disabled = busy || !!snapshot.history.pending;
  function apply(payload: Deletion, never = false) {
    setPending(undefined);
    void load(payload, () => {
      if (never) setConfirm(false);
      selection.setSelected([]);
      if (editor.item && payload.ids.includes(editor.item.id)) editor.close();
      setDeleted(payload);
    });
  }
  async function remove(ids: string[]) {
    if (disabled) return;
    setProblem("");
    setBusy(true);
    try {
      const payload = {
        action: "deleteresources" as const,
        ids,
        version: snapshot.version,
      };
      const { review, changes } = await request<Plan>(payload);
      if (!review) throw new Error("Could not verify deletion.");
      if (confirm) {
        setSkip(false);
        const mark = "Remove link · ";
        setLinks(
          changes
            .filter((line) => line.startsWith(mark))
            .map((line) => line.slice(mark.length)),
        );
        setPending({ ...payload, review });
      } else {
        setBusy(false);
        apply({ ...payload, review });
        return;
      }
    } catch (error) {
      setProblem(String(error));
    }
    setBusy(false);
  }
  const ids = new Set(pending?.ids);
  const items = pending
    ? snapshot.inventory.items.filter((r) => ids.has(r.id))
    : [];
  return {
    remove: disabled ? undefined : remove,
    notice: deleted && (
      <UndoNotice
        model={model}
        review={deleted.review}
        close={() => setDeleted(undefined)}
      >
        {deleted.ids.length === 1
          ? "Resource deleted"
          : deleted.ids.length + " resources deleted"}
      </UndoNotice>
    ),
    dialog: pending && (
      <Dialog
        title={
          items.length === 1
            ? "Delete " + displayName(items[0]) + "?"
            : `Delete ${items.length} resources?`
        }
        close={() => setPending(undefined)}
        busy={busy}
        className="w-[460px]"
      >
        <p className="mb-3 text-sm">
          This deletes from {host === "This computer" ? "this computer" : host}.
          You can undo it in History.
        </p>
        <ul className="max-h-[40vh] list-none divide-y divide-line overflow-auto rounded-lg border border-line p-0">
          {items.map((r) => {
            const root =
              r.kind === "Skill" && snapshot.catalog.sources.includes(r.path);
            const entry =
              r.kind === "MCP" ||
              (r.kind === "Hook" &&
                r.scope !== "Source" &&
                !r.id.startsWith("native:"));
            return (
              <li key={r.id} className="px-3 py-2.5 text-sm wrap-anywhere">
                <div className="flex justify-between gap-3">
                  <span className="font-medium">{displayName(r)}</span>
                  <small className="flex-none">
                    {entry
                      ? "Config entry"
                      : r.kind === "Skill" && !root
                        ? "Entire skill folder"
                        : "File"}
                  </small>
                </div>
                <div className="mt-0.5 text-xs text-muted">
                  {short(r.path, snapshot.home)}
                  {root ? "/SKILL.md" : ""}
                </div>
                {r.links
                  ?.filter((path) => links.includes(path))
                  .map((path) => (
                    <div key={path} className="mt-0.5 text-xs text-muted">
                      Also removes the link {short(path, snapshot.home)}
                    </div>
                  ))}
              </li>
            );
          })}
        </ul>
        <label className="mt-4 flex w-fit items-center gap-2 text-sm">
          <input
            type="checkbox"
            checked={skip}
            onChange={(e) => setSkip(e.target.checked)}
          />
          Never show again
        </label>
        <DialogActions cancel={() => setPending(undefined)} busy={busy}>
          <button
            className={dangerous}
            disabled={busy}
            onClick={() => apply(pending, skip)}
          >
            Delete
          </button>
        </DialogActions>
      </Dialog>
    ),
  };
}
