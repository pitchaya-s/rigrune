import { useState } from "react";
import { Check, FolderUp } from "lucide-react";
import { CollectionFolder } from "../components/CollectionFolder";
import { DialogActions } from "../components/Dialog";
import { cn, member, members, option, primary } from "../components/ui";
import { folderOf, folders, leafOf } from "../lib/collections";
import { belongs, toggle, type Catalog } from "../lib/types";

type Props = {
  catalog: Catalog;
  busy: boolean;
  close: () => void;
  move: (names: string[], folder: string) => void;
};

/** A folder is a collection with others inside, so it deploys them all. */
export function NewFolder({ catalog, busy, close, move }: Props) {
  const [name, setName] = useState("");
  const [chosen, setChosen] = useState<string[]>([]);
  const folder = name.trim();
  const taken = catalog.groups.includes(folder);
  const top = catalog.groups.filter((g) => !folderOf(g));
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        move(chosen, folder);
      }}
    >
      <label>
        Name
        <input
          required
          autoFocus
          className="mt-1.5"
          placeholder="Work"
          value={name}
          onChange={(e) => setName(e.target.value)}
        />
      </label>
      {taken && (
        <p role="alert" className="text-warn">
          You already have a collection with this name.
        </p>
      )}
      {top.length > 0 && (
        <fieldset className="mx-0 mt-4 mb-0 min-w-0 border-0 p-0">
          <legend className="p-0 text-sm font-medium">
            Collections to put in it
          </legend>
          <div className={cn(members, "-mx-2.75 mt-1 max-h-65")}>
            {top.map((g) => (
              <label key={g} className={member}>
                <input
                  type="checkbox"
                  checked={chosen.includes(g)}
                  onChange={() => setChosen(toggle(chosen, g))}
                />
                <CollectionFolder name={g} catalog={catalog} />
                {g}
              </label>
            ))}
          </div>
        </fieldset>
      )}
      <p className="text-muted">
        You can deploy the folder to deploy everything in it. What is deployed
        now stays deployed.
      </p>
      <DialogActions cancel={close} busy={busy}>
        <button className={primary} disabled={busy || !folder || taken}>
          Create folder
        </button>
      </DialogActions>
    </form>
  );
}

export function MoveToFolder({
  catalog,
  group,
  busy,
  close,
  move,
}: Props & { group: string }) {
  const [name, setName] = useState("");
  const now = folderOf(group);
  const places = folders(catalog.groups).filter((g) => !belongs([g], group));
  const row = (folder: string) => (
    <button
      key={folder}
      type="button"
      className={option}
      disabled={busy || folder === now}
      onClick={() => move([group], folder)}
    >
      {folder ? (
        <CollectionFolder name={folder} catalog={catalog} />
      ) : (
        <FolderUp className="text-muted" />
      )}
      <span className="min-w-0 flex-1">{folder || "Top level"}</span>
      {folder === now && <Check className="ml-auto text-purple" />}
    </button>
  );
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        move([group], name.trim());
      }}
    >
      {(now || places.length > 0) && (
        <div className="mb-4 max-h-65 overflow-auto">
          {row("")}
          {places.map(row)}
        </div>
      )}
      <label>
        New folder
        <input
          autoFocus
          className="mt-1.5"
          placeholder="Work"
          value={name}
          onChange={(e) => setName(e.target.value)}
        />
      </label>
      <DialogActions cancel={close} busy={busy}>
        <button className={primary} disabled={busy || !name.trim()}>
          Move {leafOf(group)}
        </button>
      </DialogActions>
    </form>
  );
}
