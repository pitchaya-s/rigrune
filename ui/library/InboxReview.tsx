import { CollectionFolder } from "../components/CollectionFolder";
import { useState } from "react";
import { ArrowRight, FolderPlus } from "lucide-react";
import { propose, type Proposal } from "./organization";
import type { Catalog, Resource } from "../lib/types";
import { alert, change, cn, line, primary } from "../components/ui";

const proposalLabel =
  "m-0 flex cursor-pointer items-center gap-2.5 wrap-anywhere";

type Props = {
  catalog: Catalog;
  items: Resource[];
  busy: boolean;
  apply: (draft: Proposal[], count: number) => void;
};

export function InboxReview({ catalog, items, busy, apply }: Props) {
  const [draft, setDraft] = useState(() => propose(items, catalog));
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
        Review matches from names, skill descriptions, tags and saved filters. A
        resource can join several collections. Existing assignments stay
        unchanged.
      </p>
      {!draft.length && (
        <p className={change}>
          No matches yet. Save a filter for these resources or select them in
          the Inbox and choose Organize.
        </p>
      )}
      <datalist id="inbox-destinations">
        {catalog.groups.map((g) => (
          <option key={g} value={g} />
        ))}
      </datalist>
      <div className="max-h-[52vh] overflow-y-auto">
        {draft.map(({ title, group, rows, included }, i) => {
          const existing = catalog.groups.includes(group.trim());
          return (
            <div
              key={title}
              className="mx-0 mt-0 mb-2.5 rounded-xl border border-line"
            >
              <div className="grid grid-cols-[minmax(0,1fr)_auto_minmax(0,1.25fr)] items-center gap-3.5 rounded-t-xl bg-bg px-3.5 py-2">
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
                <ArrowRight className="text-muted" />
                <div className="relative">
                  {existing ? (
                    <CollectionFolder
                      className="absolute top-2.5 left-2.75"
                      name={group.trim()}
                      catalog={catalog}
                    />
                  ) : (
                    <FolderPlus className="absolute top-2.5 left-2.75 text-purple" />
                  )}
                  <input
                    className="pl-9"
                    list="inbox-destinations"
                    aria-label={"Collection for " + title}
                    placeholder="Choose a collection"
                    value={group}
                    onChange={(e) => update(i, { group: e.target.value })}
                  />
                </div>
              </div>
              <details open={i === 0} className="px-3.5">
                <summary className="cursor-pointer px-0 py-3 text-xs text-muted">
                  {included.size} of {rows.length} selected ·{" "}
                  {existing
                    ? "Existing collection"
                    : group.trim()
                      ? "New collection"
                      : "Multiple destinations"}
                </summary>
                {rows.map(({ item, reason }) => (
                  <label
                    key={item.id}
                    title={item.path}
                    className={cn(
                      proposalLabel,
                      "border-t border-line px-0 py-2.5 text-sm",
                    )}
                  >
                    <input
                      type="checkbox"
                      aria-label={item.name + " in " + title}
                      checked={included.has(item.id)}
                      onChange={(e) => {
                        const next = new Set(included);
                        if (e.target.checked) next.add(item.id);
                        else next.delete(item.id);
                        update(i, { included: next });
                      }}
                    />
                    <span>
                      {item.name}{" "}
                      <small className="ml-1.5">
                        {item.kind} · {item.readers[0]}
                      </small>
                    </span>
                    <small
                      className="ml-auto max-w-[40%] overflow-hidden rounded-[5px] bg-pale px-1.75 py-0.75 text-ellipsis whitespace-nowrap text-purple"
                      title={reason}
                    >
                      {reason}
                    </small>
                  </label>
                ))}
              </details>
            </div>
          );
        })}
      </div>
      {!!draft.length && (
        <>
          {invalid && (
            <p className={alert}>
              Enter a valid destination for each selection. Use a slash for
              nested collections.
            </p>
          )}
          <div className={line}>
            <small>
              {destinations.size}{" "}
              {destinations.size === 1 ? "collection" : "collections"} ·{" "}
              {remaining} left in this selection
            </small>
            <button
              className={cn(primary, "mt-3.5")}
              disabled={invalid || !ids.size}
              onClick={() => apply(draft, ids.size)}
            >
              Organize {ids.size} {ids.size === 1 ? "resource" : "resources"}
            </button>
          </div>
        </>
      )}
    </fieldset>
  );
}
