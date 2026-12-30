import { testItem } from "./FileActions";
import { inspectLabel } from "./inspection";
import { usePreferences } from "../settings/preferences";
import { useEffect, useState } from "react";
import {
  LayoutGrid,
  Share2,
  Star,
  FolderPlus,
  Link2,
  X,
  Tags,
  PackageOpen,
  PanelRight,
  Pencil,
  Trash2,
  Copy,
  LibraryBig,
} from "lucide-react";
import { type Open, type Navigate, type Modal, all } from "../app/navigation";
import { deployable, displayName, kindName, kindOrder } from "../lib/kinds";
import { place } from "./place";
import {
  anchorOf,
  ContextMenu,
  type MenuAnchor,
  type MenuItem,
} from "../components/ContextMenu";
import {
  type Snapshot,
  type Resource,
  type Labels,
  type Assignment,
  toggle,
} from "../lib/types";

import { useNow } from "../lib/now";
import { ago, listNames, type Activity } from "./activity";
import { CollectionChips } from "./CollectionChips";
import { useResourceColumns } from "./useResourceColumns";
import { dragLabel } from "../components/dragLabel";
import { ResourceIcon } from "../components/resources/ResourceIcon";
import { resolveIcon } from "../components/resources/icons";
import { notices } from "../app/scanNotices";
import { readersAt } from "./organization";
import type { Copying } from "./useCopyToLibrary";
import { FittedLogos } from "../components/harnesses/HarnessLogo";
import { useRows } from "../components/useRows";
import { cn, empty, outline, primary, state } from "../components/ui";

import {
  gridHeader,
  gridRow,
  sortRows,
  useTableSort,
} from "../components/ResourceGrid";

type SortKey = "name" | "type" | "readers" | "collections" | "used";
const columns: { key: SortKey; label: string; resize?: 0 | 1 }[] = [
  { key: "name", label: "Resource", resize: 0 },
  { key: "type", label: "Type" },
  { key: "readers", label: "Harnesses", resize: 1 },
  { key: "collections", label: "Collections" },
  { key: "used", label: "Last used" },
];

export function ResourceTable({
  discover,
  remove,
  copying,
  snapshot,
  selected,
  setSelected,
  open,
  inspect,
  update,
  visible,
  labels,
  active,
  copies,
  item,
  inspector,
  focus,
  setFocus,
  setInspector,
  displayedLocations,
  navigate,
  view,
  filtered,
  manageHarnesses,
  hiddenResources,
  activity,
}: {
  activity?: Activity;
  discover: () => void;
  remove?: (ids: string[]) => void;
  copying: Copying;
  snapshot: Snapshot;
  selected: string[];
  setSelected: (ids: string[]) => void;
  open: Open;
  inspect: (id: string) => void;
  update: (
    ids: string[],
    edit: (l: Labels) => void,
    after?: () => void,
  ) => void;
  visible: Resource[];
  labels: (id: string) => Labels;
  active: (id: string) => Assignment[];
  copies: Map<string, Resource[]>;
  item: Resource | undefined;
  inspector: boolean;
  /** The resource someone chose, or an empty string. */
  focus: string;
  setFocus: (id: string) => void;
  setInspector: (v: boolean) => void;
  displayedLocations: string[];
  navigate: Navigate;
  view: string;
  filtered: boolean;
  manageHarnesses: () => void;
  hiddenResources: boolean;
}) {
  const {
    compact: [compact],
  } = usePreferences();
  const maxReaders = visible.reduce(
    (most, r) => Math.max(most, readersAt(r, displayedLocations).length),
    0,
  );
  const showUse =
    !!activity &&
    visible.some((r) => {
      const use = activity.items[r.id];
      return use?.last || use?.unused;
    });
  const {
    header,
    grid,
    divider,
    readerWidth,
    collectionWidth,
    resetButton,
    usedShown,
    typeShown,
  } = useResourceColumns(maxReaders, showUse);
  const [menu, setMenu] = useState<MenuAnchor & { id: string }>();
  const { sort, heading } = useTableSort<SortKey>();
  const sortValue = {
    name: (r: Resource) => displayName(r).replace(/^\.+/, "").toLowerCase(),
    type: (r: Resource) => kindOrder.indexOf(r.kind),
    // Most readers first reads better than fewest, so this one starts high.
    readers: (r: Resource) => -readersAt(r, displayedLocations).length,
    collections: (r: Resource) =>
      labels(r.id).groups[0]?.toLowerCase() ?? "\uffff",
    // Latest first, then unused, then those no harness records.
    used: (r: Resource) => {
      const use = activity?.items[r.id];
      return use?.last ? -Date.parse(use.last) : use?.unused ? 1 : 2;
    },
  };
  const rows = sortRows(visible, sort, sortValue);
  // Bring a resource opened from elsewhere into view, however far down it is.
  const { list, shown, space, reveal } = useRows(
    rows.length,
    compact ? 38 : 48,
  );
  useEffect(() => {
    if (focus)
      reveal(
        rows.findIndex((r) => r.id === focus),
        44,
      );
  }, [focus, view]);
  // Like a file manager: a right-click inside the selection acts on all of
  // it, anywhere else it acts on that row alone.
  const { shared } = snapshot.inventory;
  function rowMenu(r: Resource): MenuItem[] {
    const many = selected.length > 1 && selected.includes(r.id);
    const ids = many ? selected : [r.id];
    const favorite = ids.every((id) => labels(id).favorite);
    const chosen = many ? visible.filter((v) => ids.includes(v.id)) : [r];
    const outside = chosen.filter((v) => copying.able(v));
    const act = (m: Modal) => () => {
      if (!many) {
        setFocus(r.id);
        setSelected(m === "share" ? [r.id] : []);
      }
      open(m);
    };
    return [
      ...(many
        ? [{ heading: ids.length + " selected resources" }]
        : ([
            {
              label: "Show details",
              icon: <PanelRight />,
              onSelect: () => {
                setFocus(r.id);
                setInspector(true);
              },
            },
            {
              label: inspectLabel(r.kind),
              icon: <Pencil />,
              onSelect: () => inspect(r.id),
            },
            "separator",
          ] as MenuItem[])),
      {
        label: favorite ? "Remove from favorites" : "Add to favorites",
        icon: <Star />,
        onSelect: () => update(ids, (l) => (l.favorite = !favorite)),
      },
      {
        label: "Deploy…",
        icon: <LayoutGrid />,
        disabled: !snapshot.inventory.items.some(
          (i) => ids.includes(i.id) && deployable(i.kind),
        ),
        onSelect: act("deploy"),
      },
      { label: "Organize…", icon: <FolderPlus />, onSelect: act("organize") },
      { label: "Tags…", icon: <Tags />, onSelect: act("tags") },
      { label: "Share…", icon: <Share2 />, onSelect: act("share") },
      ...(outside.length
        ? [
            {
              label: "Copy to library",
              icon: <LibraryBig />,
              disabled: !copying.copy,
              onSelect: () => copying.copy?.(outside.map((v) => v.id)),
            },
          ]
        : []),
      ...(many
        ? []
        : ([
            "separator",
            ...(r.kind === "Skill" ? [testItem(act("test"))] : []),
            // The file it was found in only connects to a shared server.
            ...(shared?.[r.id]
              ? []
              : [
                  {
                    label: "Copy path",
                    icon: <Copy />,
                    onSelect: () =>
                      void navigator.clipboard
                        ?.writeText(r.path)
                        .catch(() => {}),
                  },
                ]),
          ] as MenuItem[])),
      "separator",
      {
        label: many ? "Delete resources" : "Delete resource",
        icon: <Trash2 />,
        danger: true,
        disabled: !remove,
        onSelect: () => remove?.(ids),
      },
    ];
  }
  const selectedIds = new Set(selected);
  const isVisibleSelection =
    visible.length > 0 && visible.every((r) => selectedIds.has(r.id));
  const items = snapshot.inventory.items;
  const linked =
    !items.length &&
    notices(snapshot.inventory.warnings, snapshot.home).some((n) => n.folder);
  return (
    <>
      {selected.length > 0 && (
        <div className="@container bg-pale">
          <div className="flex min-h-10.25 flex-wrap items-center gap-x-0.5 py-0.75 pr-4 pl-6.5 text-xs text-purple max-[1150px]:pl-4 @max-[600px]:[&_button]:px-1.5 @max-[600px]:[&_button:not([aria-label])_svg]:hidden [&_button]:hover:bg-[color-mix(in_srgb,var(--surface)_60%,transparent)]">
            <b className="mr-auto">{selected.length} selected</b>
            <button
              disabled={
                !items.some((r) => selectedIds.has(r.id) && deployable(r.kind))
              }
              onClick={() => open("deploy")}
            >
              <LayoutGrid />
              Deploy
            </button>
            <button onClick={() => open("tags")}>
              <Tags />
              Tags
            </button>
            <button onClick={() => open("organize")}>
              <FolderPlus />
              Organize
            </button>
            <button
              onClick={() =>
                update(
                  selected,
                  (l) => (l.favorite = true),
                  () => setSelected([]),
                )
              }
            >
              <Star />
              Favorite
            </button>
            <button onClick={() => open("share")}>
              <Share2 />
              Share
            </button>
            <button
              disabled={!remove}
              onClick={() => remove?.(selected)}
              className="hover:text-danger"
            >
              <Trash2 />
              Delete
            </button>
            <button
              aria-label="Deselect"
              title="Clear selection"
              onClick={() => setSelected([])}
            >
              <X />
            </button>
          </div>
        </div>
      )}
      <div className="flex-1 overflow-auto [scrollbar-width:thin]">
        <div ref={header} style={grid} className={gridHeader}>
          <input
            type="checkbox"
            aria-label="Select visible"
            title={"Select all " + visible.length + " matching resources"}
            checked={isVisibleSelection}
            onChange={() =>
              setSelected(isVisibleSelection ? [] : visible.map((r) => r.id))
            }
          />
          {columns
            .filter(
              ({ key }) =>
                (key !== "type" || typeShown) && (key !== "used" || usedShown),
            )
            .map(({ key, label, resize }) => (
              <div
                key={key}
                className="relative flex items-center self-stretch"
              >
                {heading(key, label, key === "readers")}
                {resize !== undefined && divider(resize, label)}
              </div>
            ))}
          {resetButton}
        </div>
        <div ref={list} style={space}>
          {shown.map((i) => {
            const r = rows[i];
            const l = labels(r.id);
            const readers = readersAt(r, displayedLocations);
            const current = item?.id === r.id && inspector;
            const deployed = active(r.id).length > 0;
            const same = view !== "Duplicates" && copies.get(r.id);
            return (
              <div
                key={r.id}
                data-row={i}
                style={grid}
                draggable
                onDragStart={(e) => {
                  e.dataTransfer.setData("application/x-rigrune", r.id);
                  dragLabel(e, e.currentTarget.querySelector("button")!);
                }}
                className={cn(
                  gridRow(compact, current, selectedIds.has(r.id)),
                  compact ? "h-9.5" : "h-12",
                )}
                onClick={() => {
                  setFocus(r.id);
                  setInspector(true);
                }}
                onContextMenu={(e) => {
                  e.preventDefault();
                  if (!selectedIds.has(r.id)) setFocus(r.id);
                  setMenu({ ...anchorOf(e), id: r.id });
                }}
              >
                <input
                  type="checkbox"
                  aria-label={"Select " + displayName(r)}
                  checked={selectedIds.has(r.id)}
                  onClick={(e) => e.stopPropagation()}
                  onChange={() => setSelected(toggle(selected, r.id))}
                />
                <button className="justify-start gap-2 p-0 text-left font-medium text-ink hover:bg-transparent hover:text-purple">
                  <ResourceIcon
                    kind={r.kind}
                    icon={resolveIcon(r, snapshot.catalog)}
                    color={l.icon_color}
                    className="-ml-1"
                  />
                  <span className="min-w-0">
                    <span className="flex items-center gap-1.5">
                      <span className="truncate" title={r.name}>
                        {displayName(r)}
                      </span>
                      {deployed && (
                        <span title="Deployed" className="flex-none">
                          <Link2 className="size-3.5 text-green" />
                          <span className="sr-only">Deployed</span>
                        </span>
                      )}
                      {same && (
                        <span
                          className={cn(
                            state("different"),
                            "h-4.5 flex-none px-1.5 text-2xs",
                          )}
                          title={
                            "Same contents as " +
                            same
                              .map((o) => `${o.name} in ${place(o, snapshot)}`)
                              .join(", ")
                          }
                        >
                          Duplicate
                        </span>
                      )}
                    </span>
                    <small
                      className="block truncate"
                      title={shared?.[r.id] ? undefined : r.path}
                    >
                      {place(r, snapshot)}
                    </small>
                  </span>
                </button>
                {typeShown && (
                  <span className="truncate text-xs text-muted">
                    {kindName(r.kind)}
                  </span>
                )}
                <div className="relative min-w-0 overflow-hidden">
                  <FittedLogos names={readers} width={readerWidth} />
                </div>
                <CollectionChips
                  groups={l.groups.filter((g) => view !== "group:" + g)}
                  width={collectionWidth}
                  open={(group) => {
                    navigate("group:" + group);
                    setFocus(r.id);
                  }}
                />
                {usedShown && <LastUsed id={r.id} activity={activity!} />}
                <button
                  className={cn(
                    "text-muted hover:bg-transparent hover:text-purple",
                    l.favorite
                      ? "text-[#d99413]"
                      : !current &&
                          "opacity-0 group-focus-within:opacity-100 group-hover:opacity-100",
                  )}
                  aria-label={"Favorite " + displayName(r)}
                  aria-pressed={l.favorite}
                  title={
                    l.favorite ? "Remove from favorites" : "Add to favorites"
                  }
                  onClick={(e) => {
                    e.stopPropagation();
                    update([r.id], (m) => (m.favorite = !m.favorite));
                  }}
                >
                  <Star fill={l.favorite ? "currentColor" : "none"} />
                </button>
              </div>
            );
          })}
        </div>
        {menu && visible.some((r) => r.id === menu.id) && (
          <ContextMenu
            label="Resource actions"
            at={menu}
            items={rowMenu(visible.find((r) => r.id === menu.id)!)}
            onClose={() => setMenu(undefined)}
          />
        )}
        {!visible.length && hiddenResources && !filtered ? (
          <div className={empty}>
            <PackageOpen />
            <h2>No visible resources</h2>
            <p>
              This view only includes resources for the harnesses you selected.
            </p>
            <button className={outline} onClick={manageHarnesses}>
              Manage harnesses
            </button>
          </div>
        ) : (
          !visible.length && (
            <div className={empty}>
              <PackageOpen />
              <h2>
                {!items.length
                  ? "Your library is empty"
                  : filtered
                    ? "No matching resources"
                    : view.startsWith("group:")
                      ? "This collection is empty"
                      : view === "Unused"
                        ? "Nothing unused"
                        : "Nothing here yet"}
              </h2>
              <p>
                {linked
                  ? "Your harnesses use links to folders that RigRune doesn't read until you add them."
                  : !items.length
                    ? "Add a folder that holds skills or a .mcp.json file, which RigRune reads in place. Or find something to install in Discover."
                    : filtered
                      ? "Try a different search or filter."
                      : view.startsWith("group:")
                        ? "Drag resources from another view onto this collection in the sidebar, or choose New to write one."
                        : view === "Unused"
                          ? "Resources appear here when harnesses load them for 30 days without using them."
                          : "Resources appear here as you favorite, deploy or organize them."}
              </p>
              {items.length ? (
                <button
                  className={outline}
                  onClick={() => navigate(filtered ? view : all)}
                >
                  {filtered ? "Clear filters" : "See all resources"}
                </button>
              ) : (
                <div className="mt-1 flex flex-wrap justify-center gap-2">
                  <button
                    className={primary}
                    onClick={() => open(linked ? "issues" : "add")}
                  >
                    {linked ? "See linked folders" : "Add folder"}
                  </button>
                  <button className={outline} onClick={discover}>
                    Browse Discover
                  </button>
                </div>
              )}
            </div>
          )
        )}
      </div>
    </>
  );
}

function LastUsed({ id, activity }: { id: string; activity: Activity }) {
  const now = useNow();
  const use = activity.items[id];
  const unused = use?.unused;
  return (
    <span
      className="truncate text-xs text-muted"
      title={
        use?.last
          ? Object.entries(use.uses ?? {})
              .map(([name, n]) => `${name}: ${n} in ${activity.days} days`)
              .join("\n")
          : unused
            ? `No recorded use by ${listNames(unused)} in the last ${activity.days} days`
            : undefined
      }
    >
      {use?.last ? ago(use.last, now) : unused ? "Unused" : ""}
    </span>
  );
}
