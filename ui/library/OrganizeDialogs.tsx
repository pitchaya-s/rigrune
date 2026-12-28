import { displayName } from "../lib/kinds";
import { Dialog, DialogActions } from "../components/Dialog";
import { IconChoices } from "./IconPicker";
import {
  CollectionFolder,
  CollectionGlyph,
} from "../components/CollectionFolder";
import { useState } from "react";
import { ColorChoices } from "../components/resources/ColorChoices";
import { isIconColor } from "../components/resources/iconColors";
import { Plus, Check, ChevronRight, ListChecks } from "lucide-react";
import { type Modal, type Open, type Navigate, short } from "../app/navigation";
import {
  type Snapshot,
  type Catalog,
  type Labels,
  toggle,
  getLabels,
} from "../lib/types";

import {
  kindField,
  kindLabels,
  locationField,
  readerField,
  suggested,
} from "./organization";

import { Composition } from "./Composition";
import { entriesOf } from "./sharedServers";
import { cn, option, outline, primary } from "../components/ui";

const count = (n: number) => n + (n === 1 ? " resource" : " resources");

export function OrganizeDialogs({
  snapshot,
  modal,
  value,
  setValue,
  selected,
  setSelected,
  update,
  save,
  setModal,
  readers,
  kinds,
  locations,
  query,
  setProblem,
  navigate,
  group,
  ids,
  organize,
  moveCollection,
  open,
  busy,
  suggestions,
}: {
  snapshot: Snapshot;
  modal: Modal;
  value: string;
  setValue: (s: string) => void;
  selected: string[];
  setSelected: (ids: string[]) => void;
  update: (
    ids: string[],
    edit: (l: Labels) => void,
    after?: () => void,
  ) => void;
  save: (edit: (c: Catalog) => void, after?: () => void) => void;
  setModal: (m?: Modal) => void;
  readers: string[];
  kinds: string[];
  locations: string[];
  query: string;
  setProblem: (s: string) => void;
  navigate: Navigate;
  group: string;
  ids: string[];
  moveCollection: (from: string, to: string) => void;
  organize: (ids: string[], g: string) => void;
  open: Open;
  suggestions: number;
  busy: boolean;
}) {
  const {
    inventory: { items },
    catalog: c,
  } = snapshot;
  const creating = modal === "new";
  const folderName = creating ? value.trim() : group;
  const storedColor = creating ? undefined : c.folder_colors?.[group];
  const [color, setColor] = useState(
    isIconColor(storedColor) ? storedColor : undefined,
  );
  const [icon, setIcon] = useState<string | undefined>(
    creating ? undefined : c.folder_icons?.[group],
  );
  const [choosing, setChoosing] = useState(false);
  function setAppearance(d: Catalog, nextIcon?: string, nextColor?: string) {
    if (nextIcon)
      d.folder_icons = { ...d.folder_icons, [folderName]: nextIcon };
    else if (d.folder_icons) delete d.folder_icons[folderName];
    if (nextColor)
      d.folder_colors = { ...d.folder_colors, [folderName]: nextColor };
    else if (d.folder_colors) delete d.folder_colors[folderName];
  }
  const iconChoices = (
    <IconChoices
      current={icon}
      savedColor={color}
      defaultColor="Automatic color"
      resetLabel="Use automatic folder color"
      preview={(tint) => (
        <CollectionGlyph
          name={folderName}
          icon={icon}
          color={tint}
          className="size-8"
        />
      )}
      automatic={
        <CollectionGlyph
          name={folderName}
          color={color}
          className="mx-1.5 size-5"
        />
      }
      choose={(id, tint) => {
        if (creating) {
          setIcon(id);
          setColor(tint);
          setChoosing(false);
        } else if (id === icon && tint === color) {
          setModal(undefined);
        } else {
          save(
            (d) => setAppearance(d, id, tint),
            () => setModal(undefined),
          );
        }
      }}
    />
  );
  const addGroup = () => {
    const name = value.trim();
    if (!name || c.groups.includes(name)) {
      setProblem("Choose a new collection name.");
      return;
    }
    save(
      (d) => {
        setAppearance(d, icon, color);
        const parts = name.split("/");
        for (let n = 1; n <= parts.length; n++) {
          const path = parts.slice(0, n).join("/");
          if (!d.groups.includes(path)) d.groups.push(path);
        }
        for (const id of selected) {
          const meta = getLabels(d, id);
          meta.groups.push(name);
          d.labels[id] = meta;
        }
      },
      () => {
        navigate("group:" + name);
        setModal(undefined);
      },
    );
  };

  const close = () => setModal(undefined);
  const typed = value
    .split(",")
    .map((v) => v.trim())
    .filter(Boolean);
  const retag = (edit: (tags: string[]) => string[]) =>
    update(selected, (l) => (l.tags = edit(l.tags)), close);
  // Suggestions leave out tags that a resource already has.
  const ideas =
    modal === "tags"
      ? items.flatMap((item) => {
          if (!selected.includes(item.id)) return [];
          const { tags: current } = getLabels(c, item.id);
          const tags = suggested(item).filter((t) => !current.includes(t));
          return tags.length ? [{ item, tags }] : [];
        })
      : [];
  // Only what narrows the list is worth reading back.
  const narrowed = [
    kinds.map((k) => kindLabels[k] ?? k).join(", ") || "everything",
    locations.length &&
      "in " + locations.map((l) => short(l, snapshot.home)).join(", "),
    readers.length && "read by " + readers.join(", "),
    query && "matching “" + query + "”",
  ]
    .filter(Boolean)
    .join(" ");

  return (
    <>
      {modal === "tags" && (
        <form
          onSubmit={(e) => {
            e.preventDefault();
            retag((tags) => [...new Set([...tags, ...typed])]);
          }}
        >
          <label>
            Tags, separated by commas
            <input
              className="mt-1.5"
              value={value}
              placeholder="design, frontend"
              onChange={(e) => setValue(e.target.value)}
            />
          </label>
          {ideas.length > 0 && (
            <>
              <h3>Suggested from names and descriptions</h3>
              <ul className="m-0 max-h-47.5 list-none overflow-auto p-0">
                {ideas.map(({ item, tags }) => (
                  <li key={item.id} className="flex gap-3 py-1">
                    <span className="min-w-0 flex-1 truncate">
                      {displayName(item)}
                    </span>
                    <span className="text-muted">{tags.join(", ")}</span>
                  </li>
                ))}
              </ul>
            </>
          )}
          <DialogActions
            cancel={close}
            busy={busy}
            note={
              ideas.length > 0 && (
                <button
                  type="button"
                  className="-ml-2 text-purple"
                  disabled={busy}
                  onClick={() =>
                    save((d) => {
                      for (const { item, tags } of ideas) {
                        const labels = getLabels(d, item.id);
                        labels.tags = [...labels.tags, ...tags];
                        d.labels[item.id] = labels;
                      }
                    }, close)
                  }
                >
                  Add suggested
                </button>
              )
            }
          >
            <button
              type="button"
              className={outline}
              disabled={busy || !typed.length}
              onClick={() =>
                retag((tags) => tags.filter((t) => !typed.includes(t)))
              }
            >
              Remove
            </button>
            <button className={primary} disabled={busy || !typed.length}>
              Add
            </button>
          </DialogActions>
        </form>
      )}
      {modal === "filter" && (
        <form
          onSubmit={(e) => {
            e.preventDefault();
            const key = value.trim();
            if (!key || key in c.filters) {
              setProblem("Use a unique filter name.");
              return;
            }
            save(
              (d) => {
                d.filters[key] = {
                  query,
                  reader: readerField(readers),
                  kind: kindField(kinds),
                  location: locationField(locations),
                };
              },
              () => {
                navigate("saved:" + key);
                setModal(undefined);
              },
            );
          }}
        >
          <p>
            Adds a view to the sidebar with {narrowed}. It keeps up as your
            library changes.
          </p>
          <label>
            Name
            <input
              required
              autoFocus
              className="mt-1.5"
              value={value}
              onChange={(e) => setValue(e.target.value)}
            />
          </label>
          <DialogActions cancel={close} busy={busy}>
            <button className={primary} disabled={busy}>
              Save filter
            </button>
          </DialogActions>
        </form>
      )}
      {modal === "collectionIcon" && (
        <fieldset className="m-0 min-w-0 border-0 p-0" disabled={busy}>
          {iconChoices}
        </fieldset>
      )}
      {choosing && (
        <Dialog
          title="Choose collection icon"
          close={() => setChoosing(false)}
          className="w-[420px]"
        >
          {iconChoices}
        </Dialog>
      )}
      {modal === "rename" && (
        <form
          onSubmit={(e) => {
            e.preventDefault();
            moveCollection(group, value.trim());
          }}
        >
          <label>
            Name
            <input
              required
              autoFocus
              className="mt-1.5"
              value={value}
              onChange={(e) => setValue(e.target.value)}
            />
          </label>
          <p className="text-muted">
            Use a slash to move it inside another collection. Its deployments
            keep working under the new name.
          </p>
          <DialogActions cancel={close} busy={busy}>
            <button className={primary} disabled={busy}>
              Rename
            </button>
          </DialogActions>
        </form>
      )}
      {modal === "new" && (
        <form
          onSubmit={(e) => {
            e.preventDefault();
            addGroup();
          }}
        >
          <label>
            Name
            <input
              aria-label="Collection name"
              autoFocus
              className="mt-1.5"
              value={value}
              placeholder="Frontend"
              onChange={(e) => setValue(e.target.value)}
              required
            />
          </label>
          <p className="text-muted">
            {selected.length > 0 && (
              <>Starts with the {count(selected.length)} you selected. </>
            )}
            Use a slash to put it inside another, like Work/Frontend.
          </p>
          <div className="my-3 grid gap-2.5">
            <button
              type="button"
              className={cn(outline, "justify-self-start")}
              onClick={() => setChoosing(true)}
            >
              <CollectionGlyph
                name={folderName}
                icon={icon}
                color={color}
                className="size-5"
              />
              Choose icon
            </button>
            <ColorChoices
              label="Folder color"
              value={color}
              resetLabel="Use automatic folder color"
              onChange={setColor}
            />
          </div>
          {suggestions > 0 && !selected.length && (
            <button
              type="button"
              className="mt-5 w-full justify-start gap-3 rounded-lg border border-line px-3 py-2.5 text-left font-normal hover:bg-bg"
              onClick={() => open("suggest")}
            >
              <ListChecks className="text-purple" />
              <span className="min-w-0 flex-1">
                <span className="block font-medium text-ink">
                  Suggest collections
                </span>
                <small className="block text-xs text-muted">
                  Review groupings for resources in your Inbox
                </small>
              </span>
              <ChevronRight className="text-muted" />
            </button>
          )}
          <DialogActions cancel={close} busy={busy}>
            <button className={primary} disabled={busy}>
              Create collection
            </button>
          </DialogActions>
        </form>
      )}
      {modal === "composition" && (
        <Composition
          snapshot={snapshot}
          group={group}
          busy={busy}
          close={close}
          save={(recipe) =>
            save(
              (d) => {
                const { shared } = snapshot.inventory;
                const omit = recipe.omit.flatMap((id) => entriesOf(id, shared));
                d.recipes = Object.fromEntries([
                  ...Object.entries(d.recipes),
                  [group, { ...recipe, omit }],
                ]);
              },
              () => setModal(undefined),
            )
          }
        />
      )}
      {modal === "organize" && (
        <>
          <p>
            {c.groups.length
              ? "Choose a collection to add " +
                (ids.length === 1 ? "it" : "them") +
                " to. Choose a ticked one to take " +
                (ids.length === 1 ? "it" : "them") +
                " out."
              : "You have no collections yet. A collection keeps resources together so you can deploy them as one."}
          </p>
          {c.groups.map((g) => {
            const checked = ids.every((id) =>
              getLabels(c, id).groups.includes(g),
            );
            return (
              <button
                className={option}
                key={g}
                onClick={() =>
                  checked
                    ? update(
                        ids,
                        (l) => (l.groups = toggle(l.groups, g)),
                        () => setModal(undefined),
                      )
                    : organize(ids, g)
                }
              >
                <CollectionFolder name={g} catalog={c} />
                <span className="min-w-0 flex-1">{g}</span>
                {checked ? (
                  <Check className="ml-auto text-purple" />
                ) : (
                  <Plus className="ml-auto text-muted" />
                )}
              </button>
            );
          })}
          <button
            className={cn(outline, "mt-3.5")}
            onClick={() => {
              setSelected(ids);
              open("new");
            }}
          >
            <Plus />
            New collection
          </button>
        </>
      )}
    </>
  );
}
