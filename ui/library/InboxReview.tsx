import { displayName } from "../lib/kinds";
import { CollectionField } from "../components/CollectionChoice";
import { useState } from "react";
import { propose, type Proposal } from "./organization";
import type { Catalog, Resource } from "../lib/types";
import { DialogActions } from "../components/Dialog";
import { short } from "../app/navigation";
import { alert, cn, primary } from "../components/ui";

const proposalLabel =
  "m-0 flex cursor-pointer items-center gap-2.5 wrap-anywhere";

type Props = {
  catalog: Catalog;
  items: Resource[];
  home: string;
  busy: boolean;
  apply: (draft: Proposal[], count: number) => void;
  close: () => void;
};

const count = (n: number, noun: string) =>
  n + " " + noun + (n === 1 ? "" : "s");

export function InboxReview({
  catalog,
  items,
  home,
  busy,
  apply,
  close,
}: Props) {
  const [draft, setDraft] = useState(() => propose(items, catalog, home));
  function update(index: number, changes: Partial<Proposal>) {
    setDraft((rows) =>
      rows.map((section, i) =>
        i === index ? { ...section, ...changes } : section,
      ),
    );
  }
  const ids = new Set(draft.flatMap((d) => [...d.included]));
  const destinations = new Set(
    draft.filter((d) => d.included.size).map((d) => d.group.trim()),
  );
  const invalid = [...destinations].some(
    (g) =>
      g.split("/").some((part) => !part || part.trim() !== part) ||
      new TextEncoder().encode(g).length > 180,
  );
  const remaining = items.length - ids.size;
  return (
    <fieldset className="m-0 min-w-0 border-0 p-0" disabled={busy}>
      <p>
        {draft.length
          ? "Grouped by names, skill descriptions, tags and saved filters. A resource can go in several collections, and nothing is deployed yet."
          : "Nothing in the Inbox fits a group. Select resources there and choose Organize to group them yourself."}
      </p>
      <div className="max-h-[calc(56vh/var(--ui-scale))] overflow-y-auto border-line [&:not(:empty)]:border-y">
        {draft.map(({ title, group, rows, included }, i) => {
          const existing = catalog.groups.includes(group.trim());
          return (
            <div key={title} className="border-line not-first:border-t">
              <div className="grid grid-cols-[minmax(0,1fr)_minmax(0,1fr)] items-center gap-3.5 pt-3">
                <label className={proposalLabel}>
                  <input
                    type="checkbox"
                    aria-label={"Select all in " + title}
                    checked={included.size === rows.length}
                    ref={(node) => {
                      if (node)
                        node.indeterminate =
                          included.size > 0 && included.size < rows.length;
                    }}
                    onChange={(e) =>
                      update(i, {
                        included: new Set(
                          e.target.checked ? rows.map((r) => r.item.id) : [],
                        ),
                      })
                    }
                  />
                  {title}
                </label>
                <CollectionField
                  inlineLabel={"Collection for " + title}
                  catalog={catalog}
                  value={group}
                  choose={(group) => update(i, { group })}
                  disabled={busy}
                />
              </div>
              <details open={i === 0} className="pb-2">
                <summary className="cursor-pointer px-0 py-2 text-xs text-muted">
                  {included.size === rows.length
                    ? count(rows.length, "resource")
                    : included.size + " of " + count(rows.length, "resource")}
                  {existing
                    ? ", added to what's there"
                    : group.trim()
                      ? ", in a new collection"
                      : ". Choose where they go."}
                </summary>
                {rows.map(({ item, reason }) => (
                  <label
                    key={item.id}
                    title={item.path}
                    className={cn(
                      proposalLabel,
                      "py-1.5 pl-6 text-sm font-normal",
                    )}
                  >
                    <input
                      type="checkbox"
                      aria-label={displayName(item) + " in " + title}
                      checked={included.has(item.id)}
                      onChange={(e) => {
                        const next = new Set(included);
                        if (e.target.checked) next.add(item.id);
                        else next.delete(item.id);
                        update(i, { included: next });
                      }}
                    />
                    <span>
                      {displayName(item)}{" "}
                      <small className="ml-1.5">{short(item.path, home)}</small>
                    </span>
                    <small
                      className="ml-auto max-w-[45%] truncate"
                      title={reason}
                    >
                      Matches {reason}
                    </small>
                  </label>
                ))}
              </details>
            </div>
          );
        })}
      </div>
      {invalid && (
        <p className={cn(alert, "mt-3")}>
          Choose a collection for each group you've ticked. Use a slash to put
          one inside another.
        </p>
      )}
      <DialogActions
        cancel={close}
        label={draft.length ? "Cancel" : "Close"}
        busy={busy}
        note={
          draft.length > 0 &&
          remaining > 0 && (
            <small>
              {count(remaining, "resource")}{" "}
              {remaining === 1 ? "stays" : "stay"} in the Inbox
            </small>
          )
        }
      >
        {draft.length > 0 && (
          <button
            className={primary}
            disabled={invalid || !ids.size}
            onClick={() => apply(draft, ids.size)}
          >
            Organize {count(ids.size, "resource")}
          </button>
        )}
      </DialogActions>
    </fieldset>
  );
}
