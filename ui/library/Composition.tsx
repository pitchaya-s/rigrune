import { nameOf } from "../lib/kinds";
import { useState } from "react";
import { toggle, type Recipe, type Snapshot } from "../lib/types";
import { short } from "../app/navigation";
import { DialogActions } from "../components/Dialog";
import { member, members, primary } from "../components/ui";

export function Composition({
  snapshot,
  group,
  save,
  close,
  busy,
}: {
  snapshot: Snapshot;
  group: string;
  save: (r: Recipe) => void;
  close: () => void;
  busy: boolean;
}) {
  const { catalog, memberships, inventory } = snapshot;
  const [draft, setDraft] = useState<Recipe>(
    catalog.recipes[group] ?? { includes: [], filters: [], omit: [] },
  );
  const ids = [...new Set([...Object.keys(memberships[group]), ...draft.omit])];
  const resources = new Map(inventory.items.map((r) => [r.id, r]));
  // What you added yourself needs no explanation; the rest says where it's from.
  const origin = (id: string) =>
    memberships[group][id]
      ?.filter((reason) => reason !== "Direct")
      .map((reason) =>
        reason
          .replace("Included · ", "from ")
          .replace("Filter · ", "from filter "),
      )
      .join(", ") ?? "left out";
  const options = (key: keyof Recipe, choices: string[]) =>
    choices.map((id) => (
      <label key={id} className={member}>
        <input
          type="checkbox"
          checked={draft[key].includes(id)}
          onChange={() => setDraft({ ...draft, [key]: toggle(draft[key], id) })}
        />
        {key === "omit" ? (
          <>
            <span className="truncate">{nameOf(resources, id)}</span>
            <small className="m-0! min-w-0 truncate">
              {snapshot.inventory.shared?.[id]
                ? "Shared config"
                : short(resources.get(id)?.path ?? "", snapshot.home)}
            </small>
            <small>{origin(id)}</small>
          </>
        ) : (
          id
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
      <p>
        What you add to {group}, and to collections inside it, is always
        included. These rules add more or leave some out, and keep up as your
        library changes. Deployments wait for your review.
      </p>
      <h3>Include collections</h3>
      <div className={members}>
        {available.length
          ? options("includes", available)
          : "No other collections yet."}
      </div>
      <h3>Include what saved filters match</h3>
      <div className={members}>
        {Object.keys(catalog.filters).length
          ? options("filters", Object.keys(catalog.filters))
          : "No saved filters yet. Filter the library, then choose Save filter."}
      </div>
      <h3>Leave out</h3>
      <div className={members}>
        {ids.length ? options("omit", ids) : "Nothing in this collection yet."}
      </div>
      <DialogActions cancel={close} busy={busy}>
        <button className={primary} onClick={() => save(draft)}>
          Save
        </button>
      </DialogActions>
    </fieldset>
  );
}
