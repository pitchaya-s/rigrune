import { CollectionFolder } from "../components/CollectionFolder";
import { useState } from "react";
import { ColorChoices } from "../components/resources/ColorChoices";
import { isIconColor } from "../components/resources/iconColors";
import { Plus, Check } from "lucide-react";
import { type Modal, type Open, type Navigate } from "../app/navigation";
import {
  type Snapshot,
  type Catalog,
  type Labels,
  toggle,
  getLabels,
  belongs,
} from "../lib/types";

import { kindField, kindLabels, suggested } from "./organization";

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
  filter,
  kinds,
  location,
  query,
  setProblem,
  navigate,
  group,
  ids,
  organize,
  open,
  busy,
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
  filter: string;
  kinds: string[];
  location: string;
  query: string;
  setProblem: (s: string) => void;
  navigate: Navigate;
  group: string;
  ids: string[];
  organize: (ids: string[], g: string) => void;
  open: Open;
  busy: boolean;
}) {
  const {
    inventory: { items },
    catalog: c,
  } = snapshot;
  const stored = modal === "folderColor" ? c.folder_colors?.[group] : undefined;
  const [color, setColor] = useState(isIconColor(stored) ? stored : undefined);
  const folderName = modal === "new" ? value.trim() : group;
  const choices = (
    <div className="my-3 grid gap-2.5">
      <div className="flex items-center gap-2 font-medium">
        <CollectionFolder name={folderName} preview={color} />
        <span className="truncate">
          {modal === "new" ? "Folder color" : group}
        </span>
      </div>
      <ColorChoices
        label="Folder color"
        value={color}
        resetLabel="Use automatic folder color"
        onChange={setColor}
      />
    </div>
  );
  function setFolderColor(d: Catalog) {
    if (color) d.folder_colors = { ...d.folder_colors, [folderName]: color };
    else if (d.folder_colors) delete d.folder_colors[folderName];
  }
  const rename = () => {
    const name = value.trim();
    if (
      !name ||
      name === group ||
      c.groups.includes(name) ||
      name.startsWith(group + "/")
    ) {
      setProblem("Choose an unused collection name.");
      return;
    }
    const replace = (v: string) =>
      belongs([v], group) ? name + v.slice(group.length) : v;
    save(
      (d) => {
        d.groups = d.groups.map(replace);
        if (d.folder_colors)
          d.folder_colors = Object.fromEntries(
            Object.entries(d.folder_colors).map(([key, color]) => [
              replace(key),
              color,
            ]),
          );
        d.recipes = Object.fromEntries(
          Object.entries(d.recipes).map(([key, r]) => [
            replace(key),
            { ...r, includes: r.includes.map(replace) },
          ]),
        );
        const parts = name.split("/");
        for (let i = 1; i < parts.length; i++)
          d.groups.push(parts.slice(0, i).join("/"));
        Object.values(d.labels).forEach(
          (l) => (l.groups = l.groups.map(replace)),
        );
      },
      () => {
        navigate("group:" + name);
        setModal(undefined);
      },
    );
  };
  const addGroup = () => {
    const name = value.trim();
    if (!name || c.groups.includes(name)) {
      setProblem("Choose a new collection name.");
      return;
    }
    save(
      (d) => {
        setFolderColor(d);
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
                  reader: filter,
                  kind: kindField(kinds),
                  location,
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
              location || "All scopes",
              kinds.length
                ? kinds.map((k) => kindLabels[k] ?? k).join(", ")
                : "All types",
              filter || "All readers",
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
      {modal === "folderColor" && (
        <>
          {choices}
          <button
            className={primary}
            disabled={busy || color === stored}
            onClick={() => save(setFolderColor, () => setModal(undefined))}
          >
            Apply color
          </button>
        </>
      )}
      {modal === "rename" && (
        <form
          onSubmit={(e) => {
            e.preventDefault();
            rename();
          }}
        >
          <p>
            Use a slash to move this collection under a parent. Disable existing
            assignments first.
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
          {choices}
          <button className={cn(primary, "mt-3")} disabled={busy}>
            Create collection
          </button>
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
