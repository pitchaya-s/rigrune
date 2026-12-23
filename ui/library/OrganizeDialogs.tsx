import { Dialog } from "../components/Dialog";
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
import { cn, option, outline, primary } from "../components/ui";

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

  return (
    <>
      {modal === "tags" && (
        <>
          <p>
            Enter comma-separated tags for {selected.length}{" "}
            {selected.length === 1 ? "resource" : "resources"}, or apply keyword
            suggestions to each one.
          </p>
          <input
            value={value}
            placeholder="design, frontend"
            onChange={(e) => setValue(e.target.value)}
          />
          <div className="flex flex-wrap items-center gap-2.25">
            {["Add", "Remove"].map((action) => (
              <button
                className={cn(outline, "mt-3.5")}
                key={action}
                onClick={() =>
                  update(
                    selected,
                    (l) => {
                      const tags = value
                        .split(",")
                        .map((v) => v.trim())
                        .filter(Boolean);
                      l.tags =
                        action === "Add"
                          ? [...new Set([...l.tags, ...tags])]
                          : l.tags.filter((t) => !tags.includes(t));
                    },
                    () => setModal(undefined),
                  )
                }
              >
                {action}
              </button>
            ))}
            <button
              className={cn(primary, "mt-3.5")}
              onClick={() =>
                save(
                  (d) => {
                    for (const r of items.filter((i) =>
                      selected.includes(i.id),
                    )) {
                      const m = getLabels(d, r.id);
                      m.tags = [...new Set([...m.tags, ...suggested(r)])];
                      d.labels[r.id] = m;
                    }
                  },
                  () => setModal(undefined),
                )
              }
            >
              Apply suggestions
            </button>
          </div>
          {items
            .filter((i) => selected.includes(i.id) && suggested(i).length)
            .map((i) => (
              <p key={i.id}>
                {i.name} · {suggested(i).join(", ")}
              </p>
            ))}
        </>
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
            Saves the current view:{" "}
            {[
              locations.map((l) => short(l, snapshot.home)).join(", ") ||
                "All scopes",
              kinds.length
                ? kinds.map((k) => kindLabels[k] ?? k).join(", ")
                : "All types",
              readers.join(", ") || "All readers",
              query ? "“" + query + "”" : "Any text",
            ].join(" · ")}
          </p>
          <input
            required
            value={value}
            placeholder="Filter name"
            onChange={(e) => setValue(e.target.value)}
          />
          <button className={cn(primary, "mt-3")}>Save filter</button>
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
          <p>
            Use a slash to move this collection under a parent. Its deployments
            keep working under the new name.
          </p>
          <input
            required
            value={value}
            onChange={(e) => setValue(e.target.value)}
          />
          <button className={cn(primary, "mt-3")}>Rename</button>
        </form>
      )}
      {modal === "new" && (
        <form
          onSubmit={(e) => {
            e.preventDefault();
            addGroup();
          }}
        >
          <p>
            Use a slash for nested collections.
            {selected.length
              ? " Include " + selected.length + " selected resources."
              : ""}
          </p>
          <input
            aria-label="Collection name"
            value={value}
            placeholder="Development/Frontend"
            onChange={(e) => setValue(e.target.value)}
            required
          />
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
          <button className={cn(primary, "mt-3")} disabled={busy}>
            Create collection
          </button>
          {suggestions > 0 && !selected.length && (
            <button
              type="button"
              className="mt-5 -mb-1 w-full justify-start gap-3 rounded-lg border border-line px-3 py-2.5 text-left font-normal hover:bg-bg"
              onClick={() => open("suggest")}
            >
              <ListChecks className="text-purple" />
              <span className="min-w-0 flex-1">
                <span className="block font-[590] text-ink">
                  Suggest collections
                </span>
                <small className="block text-xs text-muted">
                  Review groupings for resources in your Inbox
                </small>
              </span>
              <ChevronRight className="text-muted" />
            </button>
          )}
        </form>
      )}
      {modal === "composition" && (
        <Composition
          snapshot={snapshot}
          group={group}
          busy={busy}
          save={(recipe) =>
            save(
              (d) => {
                d.recipes = Object.fromEntries([
                  ...Object.entries(d.recipes),
                  [group, recipe],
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
            {ids.length === 1
              ? (items.find((i) => i.id === ids[0])?.name ?? "1 resource")
              : ids.length + " resources"}
            . Choose a collection to add or remove membership.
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
