import { useState } from "react";
import { toggle, type Recipe, type Snapshot } from "../lib/types";
import { cn, member, members, primary } from "../components/ui";

export function Composition({
  snapshot,
  group,
  save,
  busy,
}: {
  snapshot: Snapshot;
  group: string;
  save: (r: Recipe) => void;
  busy: boolean;
}) {
  const { catalog, memberships, inventory } = snapshot;
  const [draft, setDraft] = useState<Recipe>(
    catalog.recipes[group] ?? { includes: [], filters: [], omit: [] },
  );
  const ids = [...new Set([...Object.keys(memberships[group]), ...draft.omit])];
  const names = new Map(inventory.items.map((r) => [r.id, r.name]));
  const options = (key: keyof Recipe, choices: string[]) =>
    choices.map((id) => (
      <label key={id} className={member}>
        <input
          type="checkbox"
          checked={draft[key].includes(id)}
          onChange={() => setDraft({ ...draft, [key]: toggle(draft[key], id) })}
        />
        {key === "omit" ? (names.get(id) ?? id) : id}
        {key === "omit" && (
          <small>{memberships[group][id]?.join(", ") ?? "Excluded"}</small>
        )}
      </label>
    ));
  const available = catalog.groups.filter(
    (g) =>
      g !== group && !g.startsWith(group + "/") && !group.startsWith(g + "/"),
  );
  return (
    <fieldset
      className="m-0 min-w-0 border-0 p-0 wrap-anywhere"
      disabled={busy}
    >
      <h2>{group}</h2>
      <p className="mt-1 mb-3.5">
        Direct members and nested collections are included automatically. Rules
        follow the library on each scan. Active assignments change only after
        review.
      </p>
      <h3>Include other collections</h3>
      <div className={members}>
        {available.length
          ? options("includes", available)
          : "No other collections available."}
      </div>
      <h3>Include matches from saved filters</h3>
      <div className={members}>
        {Object.keys(catalog.filters).length
          ? options("filters", Object.keys(catalog.filters))
          : "Save a search to use it as a rule."}
      </div>
      <h3>Exclude from this collection</h3>
      <div className={members}>
        {ids.length ? options("omit", ids) : "No members yet."}
      </div>
      <button className={cn(primary, "mt-3.5")} onClick={() => save(draft)}>
        Save composition
      </button>
    </fieldset>
  );
}
