import { inspectLabel } from "./inspection";
import { usePreferences } from "../settings/preferences";
import { useMemo, useState } from "react";
import {
  LayoutGrid,
  Share2,
  Star,
  FolderPlus,
  X,
  ArrowRight,
  Tags,
  PackageOpen,
  PanelRight,
  FileText,
  Trash2,
  Copy,
} from "lucide-react";
import {
  type Open,
  type Navigate,
  type Modal,
  all,
  short,
} from "../app/navigation";
import { deployable } from "../lib/kinds";
import { likeness } from "./SimilarNames";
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

import { ago, listNames, type Activity } from "./activity";
import { CollectionChips } from "./CollectionChips";
import { useResourceColumns } from "./useResourceColumns";
import { ResourceIcon } from "../components/resources/ResourceIcon";
import { resolveIcon } from "../components/resources/icons";
import { readersAt } from "./organization";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import { cn, empty, option, outline, primary } from "../components/ui";

import {
  gridHeader,
  gridRow,
  sortRows,
  useTableSort,
} from "../components/ResourceGrid";

type SortKey = "name" | "readers" | "collections" | "used";
const columns: { key: SortKey; label: string }[] = [
  { key: "name", label: "Resource" },
  { key: "readers", label: "Readers" },
  { key: "collections", label: "Collections" },
  { key: "used", label: "Last used" },
];

export function ResourceTable({
  discover,
  remove,
  snapshot,
  selected,
  setSelected,
  open,
  inspect,
  update,
  visible,
  labels,
  active,
  similar,
  item,
  inspector,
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
  similar: Map<string, Resource[]>;
  item: Resource | undefined;
  inspector: boolean;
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
  const maxReaders = useMemo(
    () =>
      visible.reduce(
        (most, r) => Math.max(most, readersAt(r, displayedLocations).length),
        0,
      ),
    [visible, displayedLocations],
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
    readerLimit,
    collectionWidth,
    resetButton,
    usedShown,
  } = useResourceColumns(maxReaders, showUse);
  const [limit, setLimit] = useState(150);
  const [menu, setMenu] = useState<MenuAnchor & { id: string }>();
  const { sort, heading } = useTableSort<SortKey>();
  const sortValue = {
    name: (r: Resource) => r.name.toLowerCase(),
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
  // Like a file manager: a right-click inside the selection acts on all of
  // it, anywhere else it acts on that row alone.
  function rowMenu(r: Resource): MenuItem[] {
    const many = selected.length > 1 && selected.includes(r.id);
    const ids = many ? selected : [r.id];
    const favorite = ids.every((id) => labels(id).favorite);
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
              icon: <FileText />,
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
      ...(many
        ? []
        : ([
            "separator",
            {
              label: "Copy path",
              icon: <Copy />,
              onSelect: () =>
                void navigator.clipboard?.writeText(r.path).catch(() => {}),
            },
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
  // Where a resource is kept. A skill is a folder, so name its parent.
  const folder = (r: Resource) =>
    short(
      r.kind === "MCP" ? r.path : r.path.slice(0, r.path.lastIndexOf("/")),
      snapshot.home,
    );
  function alike(r: Resource) {
    const found = (similar.get(r.id) ?? []).flatMap((other) =>
      other.id === r.id ? [] : (likeness(snapshot, r.id, other.id) ?? []),
    );
    if (!found.length) return;
    return found.includes("Different") ? "Different" : "Identical";
  }
  const selectedIds = new Set(selected);
  const isVisibleSelection =
    visible.length > 0 && visible.every((r) => selectedIds.has(r.id));
  const items = snapshot.inventory.items;
  return (
    <>
      {selected.length > 0 && (
        <div className="flex min-h-10.25 flex-wrap items-center gap-x-0.5 bg-pale py-0.75 pr-4 pl-6.5 text-xs text-purple [&_button]:hover:bg-[color-mix(in_srgb,var(--surface)_60%,transparent)]">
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
          {columns.slice(0, usedShown ? 4 : 3).map(({ key, label }, index) => (
            <div key={key} className="relative flex items-center self-stretch">
              {heading(key, label, key === "readers")}
              {(index === 0 || index === 1) && divider(index, label)}
            </div>
          ))}
          {resetButton}
        </div>
        {rows.slice(0, limit).map((r) => {
          const l = labels(r.id);
          const readers = readersAt(r, displayedLocations);
          const shown = readerLimit(readers.length);
          const current = item?.id === r.id && inspector;
          return (
            <div
              key={r.id}
              style={grid}
              draggable
              onDragStart={(e) =>
                e.dataTransfer.setData("application/x-rigrune", r.id)
              }
              className={gridRow(compact, current, selectedIds.has(r.id))}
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
                aria-label={"Select " + r.name}
                checked={selectedIds.has(r.id)}
                onClick={(e) => e.stopPropagation()}
                onChange={() => setSelected(toggle(selected, r.id))}
              />
              <button className="justify-start p-0 text-left font-[590] text-ink hover:bg-transparent hover:text-purple">
                <ResourceIcon
                  kind={r.kind}
                  icon={resolveIcon(r, snapshot.catalog)}
                  color={l.icon_color}
                  className={
                    current
                      ? "shadow-[0_0_0_1px_color-mix(in_srgb,currentColor_22%,transparent)]"
                      : undefined
                  }
                />
                <span className="min-w-0">
                  <span className="block truncate" title={r.name}>
                    {r.name}
                  </span>
                  <small
                    className="mt-0.5 block truncate text-[11.5px]"
                    title={r.path}
                  >
                    {[
                      (view === "Similar names" && alike(r)) ||
                        (r.kind === "MCP" ? "MCP server" : r.kind),
                      active(r.id).length > 0 && "Deployed",
                      folder(r),
                    ]
                      .filter(Boolean)
                      .join(" · ")}
                  </small>
                </span>
              </button>
              <div
                className="relative flex items-center gap-2 overflow-hidden text-xs text-ellipsis whitespace-nowrap text-muted"
                title={readers.join(", ")}
              >
                <span className="inline-flex flex-none gap-1.5">
                  {readers.slice(0, shown).map((name) => (
                    <HarnessLogo key={name} name={name} />
                  ))}
                </span>
                {readers.length > shown && (
                  <small className="-ml-0.5 flex-none [font-size:inherit]">
                    +{readers.length - shown}
                  </small>
                )}
                <span className="sr-only">{readers.join(", ")}</span>
              </div>
              <CollectionChips groups={l.groups} width={collectionWidth} />
              {usedShown && <LastUsed id={r.id} activity={activity!} />}
              <button
                className={cn(
                  "text-muted hover:bg-transparent hover:text-purple",
                  l.favorite
                    ? "text-[#d99413]"
                    : !current &&
                        "opacity-0 group-focus-within:opacity-100 group-hover:opacity-100",
                )}
                aria-label={"Favorite " + r.name}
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
        {menu && visible.some((r) => r.id === menu.id) && (
          <ContextMenu
            label="Resource actions"
            at={menu}
            items={rowMenu(visible.find((r) => r.id === menu.id)!)}
            onClose={() => setMenu(undefined)}
          />
        )}
        {visible.length > limit && (
          <button className={option} onClick={() => setLimit(limit + 150)}>
            Show {Math.min(150, visible.length - limit)} more of{" "}
            {visible.length - limit} remaining
          </button>
        )}
        {!visible.length && hiddenResources && !filtered ? (
          <div className={empty}>
            <PackageOpen />
            <h2>No visible resources</h2>
            <p>
              This view only includes resources for the harnesses you selected.
            </p>
            <button className={outline} onClick={manageHarnesses}>
              Manage harnesses <ArrowRight />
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
                      : "Nothing here yet"}
              </h2>
              <p>
                {!items.length
                  ? "Add a folder that holds skills or a .mcp.json file, which RigRune reads in place. Or find something to install in Discover."
                  : filtered
                    ? "Try a different search or filter."
                    : view.startsWith("group:")
                      ? "Drag resources from another view onto this collection in the sidebar, or use Organize."
                      : "Resources appear here as you favorite, deploy or organize them."}
              </p>
              {items.length ? (
                <button
                  className={outline}
                  onClick={() => navigate(filtered ? view : all)}
                >
                  {filtered ? "Clear filters" : "See all resources"}
                  <ArrowRight />
                </button>
              ) : (
                <div className="mt-1 flex flex-wrap justify-center gap-2">
                  <button className={primary} onClick={() => open("add")}>
                    Add folder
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
      {use?.last ? ago(use.last) : unused ? "Unused" : "–"}
    </span>
  );
}
