import { useState } from "react";
import type { LibraryWorkspace } from "../app/useLibraryWorkspace";
import { CollectionField } from "../components/CollectionChoice";
import { DialogActions } from "../components/Dialog";
import { primary } from "../components/ui";
import { deployable, displayName } from "../lib/kinds";
import { getLabels } from "../lib/types";

const count = (n: number) => n + (n === 1 ? " resource" : " resources");

/** Puts resources in a collection, then opens Deploy on its row. */
export function DeployDialog({ model }: { model: LibraryWorkspace }) {
  const {
    snapshot: { inventory, catalog, memberships },
    group,
    library: { busy },
    selection: { ids },
    dialogs: { setModal },
    actions: { save, navigate, showSwitch },
  } = model;
  const chosen = inventory.items.filter((r) => ids.includes(r.id));
  const items = chosen.filter((r) => deployable(r.kind));
  const missing = (g: string) =>
    items.filter((r) => !memberships[g]?.[r.id]).map((r) => r.id);
  // Start from a collection that already has everything, if there is one.
  const [value, setValue] = useState(
    () =>
      [group, ...catalog.groups].find((g) => g && !missing(g).length) ??
      (items.length === 1 && !catalog.groups.includes(displayName(items[0]))
        ? displayName(items[0]).replaceAll("/", "-")
        : ""),
  );
  const name = value.trim();
  const valid =
    name.split("/").every((part) => part && part.trim() === part) &&
    new TextEncoder().encode(name).length <= 180;
  const known = catalog.groups.includes(name);
  const added = missing(name);
  const what = items.length === 1 ? displayName(items[0]) : count(items.length);
  const size = Object.keys(memberships[name] ?? {}).length;
  function next() {
    navigate("group:" + name);
    setModal(undefined);
    showSwitch(undefined, name);
  }
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        if (!valid) return;
        if (known && !added.length) return next();
        save((d) => {
          const parts = name.split("/");
          for (let n = 1; n <= parts.length; n++) {
            const path = parts.slice(0, n).join("/");
            if (!d.groups.includes(path)) d.groups.push(path);
          }
          for (const id of added) {
            const labels = getLabels(d, id);
            labels.groups.push(name);
            d.labels[id] = labels;
          }
        }, next);
      }}
    >
      <p>
        Resources deploy as part of a collection, so you can update or remove
        them together later.
      </p>
      {items.length < chosen.length && (
        <p>
          Settings and plugin files can't be deployed, so{" "}
          {count(chosen.length - items.length)} will be left out.
        </p>
      )}
      <CollectionField
        catalog={catalog}
        value={value}
        choose={setValue}
        disabled={busy}
      />
      <p className="mt-2 min-h-5 text-xs" role="status">
        {!name
          ? "Choose a collection, or type a name for a new one."
          : !valid
            ? "Use up to 180 bytes and separate names with /."
            : !known
              ? "Creates this collection with " + what + "."
              : added.length
                ? "Adds " + what + " to the " + count(size) + " already there."
                : "Already in this collection, along with everything else in it."}
      </p>
      <DialogActions cancel={() => setModal(undefined)} busy={busy}>
        <button className={primary} disabled={busy || !valid || !items.length}>
          Choose destinations
        </button>
      </DialogActions>
    </form>
  );
}
