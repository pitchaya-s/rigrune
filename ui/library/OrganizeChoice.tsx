import { Check, Plus } from "lucide-react";
import { useState } from "react";
import { CollectionFolder } from "../components/CollectionFolder";
import { SearchBox } from "../components/SearchBox";
import { cn, option, outline } from "../components/ui";
import { useRows } from "../components/useRows";
import { getLabels, type Catalog } from "../lib/types";

// Fewer than this fit in the dialog without scrolling far.
const many = 12;

/** The collections to add resources to, or to take them out of. */
export function OrganizeChoice({
  catalog,
  ids,
  toggle,
  create,
}: {
  catalog: Catalog;
  ids: string[];
  toggle: (group: string, checked: boolean) => void;
  create: (name: string) => void;
}) {
  const [query, setQuery] = useState("");
  const { groups } = catalog;
  const has = (id: string, group: string) =>
    getLabels(catalog, id).groups.includes(group);
  // Checked when the dialog opened, so they stay first while searching.
  const [first] = useState(
    () => new Set(groups.filter((g) => ids.every((id) => has(id, g)))),
  );
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  const found = groups.filter((g) =>
    words.every((word) => g.toLowerCase().includes(word)),
  );
  const shown = [
    ...found.filter((g) => first.has(g)),
    ...found.filter((g) => !first.has(g)),
  ];
  const { list, shown: drawn, space } = useRows(shown.length, 41);
  const it = ids.length === 1 ? "it" : "them";
  return (
    <>
      <p>
        {groups.length
          ? `Choose a collection to add ${it} to. Choose a ticked one to take ${it} out.`
          : "You have no collections yet. A collection keeps resources together so you can deploy them as one."}
      </p>
      {groups.length > many && (
        <SearchBox
          autoFocus
          label="Find a collection"
          className="mr-0 mb-2 flex max-w-none"
          value={query}
          onChange={setQuery}
        />
      )}
      <div
        className={cn(
          groups.length > many &&
            "-mx-2 h-[min(24rem,48vh)] overflow-auto px-2 [scrollbar-width:thin]",
        )}
      >
        <div ref={list} style={space}>
          {drawn.map((i) => {
            const g = shown[i];
            const checked = ids.every((id) => has(id, g));
            return (
              <button
                key={g}
                data-row={i}
                className={option}
                onClick={() => toggle(g, checked)}
              >
                <CollectionFolder name={g} catalog={catalog} />
                <span className="min-w-0 flex-1 truncate" title={g}>
                  {g}
                </span>
                {checked ? (
                  <Check className="ml-auto text-purple" />
                ) : (
                  <Plus className="ml-auto text-muted" />
                )}
              </button>
            );
          })}
        </div>
        {groups.length > 0 && !shown.length && (
          <p className="text-muted">No collection matches “{query.trim()}”.</p>
        )}
      </div>
      <button
        className={cn(outline, "mt-3.5")}
        onClick={() => create(shown.length ? "" : query.trim())}
      >
        <Plus />
        New collection
      </button>
    </>
  );
}
