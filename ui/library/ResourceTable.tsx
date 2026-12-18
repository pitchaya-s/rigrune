import { usePreferences } from "../settings/preferences";
import { useMemo, useState } from "react";
import {
  Share2,
  Star,
  FolderPlus,
  X,
  ArrowRight,
  Tags,
  PackageOpen,
  PanelRight,
  FileText,
  Copy,
  ArrowUp,
  ArrowDown,
} from "lucide-react";
import { type Open, type Navigate, type Modal, all } from "../app/navigation";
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

import { CollectionChips } from "./CollectionChips";
import { useResourceColumns } from "./useResourceColumns";
import { ResourceIcon } from "../components/resources/ResourceIcon";
import { resolveIcon } from "../components/resources/icons";
import { readersAt } from "./organization";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import { cn, empty, eyebrow, option, outline } from "../components/ui";

const row =
  "grid min-h-13.5 cursor-pointer items-center gap-3 border-b border-line pr-4.75 pl-6.5 text-sm [transition:background-color_0.12s] max-[1150px]:gap-2 max-[1150px]:px-3";

type SortKey = "name" | "readers" | "collections";
const columns: { key: SortKey; label: string }[] = [
  { key: "name", label: "Resource" },
  { key: "readers", label: "Readers" },
  { key: "collections", label: "Collections" },
];

export function ResourceTable({
  snapshot,
  selected,
  setSelected,
  open,
  update,
  visible,
  labels,
  active,
  item,
  inspector,
  setFocus,
  setInspector,
  displayedLocation,
  navigate,
  view,
  filtered,
  manageHarnesses,
  hiddenResources,
}: {
  snapshot: Snapshot;
  selected: string[];
  setSelected: (ids: string[]) => void;
  open: Open;
  update: (
    ids: string[],
    edit: (l: Labels) => void,
    after?: () => void,
  ) => void;
  visible: Resource[];
  labels: (id: string) => Labels;
  active: (id: string) => Assignment[];
  item: Resource | undefined;
  inspector: boolean;
  setFocus: (id: string) => void;
  setInspector: (v: boolean) => void;
  displayedLocation: string;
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
        (most, r) => Math.max(most, readersAt(r, displayedLocation).length),
        0,
      ),
    [visible, displayedLocation],
  );
  const { header, grid, divider, readerLimit, collectionWidth, resetButton } =
    useResourceColumns(maxReaders);
  const [limit, setLimit] = useState(150);
  const [menu, setMenu] = useState<MenuAnchor & { id: string }>();
  const [sort, setSort] = useState<{ key: SortKey; desc: boolean }>();
  const sortValue = {
    name: (r: Resource) => r.name.toLowerCase(),
    // Most readers first reads better than fewest, so this one starts high.
    readers: (r: Resource) => -readersAt(r, displayedLocation).length,
    collections: (r: Resource) =>
      labels(r.id).groups[0]?.toLowerCase() ?? "\uffff",
  };
  const rows = sort
    ? [...visible].sort((a, b) => {
        const [x, y] = [sortValue[sort.key](a), sortValue[sort.key](b)];
        const order =
          (x < y ? -1 : x > y ? 1 : 0) ||
          a.name.toLowerCase().localeCompare(b.name.toLowerCase());
        return sort.desc ? -order : order;
      })
    : visible;
  // Each header cycles ascending, descending, then back to the scan order.
  function cycle(key: SortKey) {
    setSort(
      sort?.key !== key
        ? { key, desc: false }
        : sort.desc
          ? undefined
          : { key, desc: true },
    );
  }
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
              label: "Inspect file",
              icon: <FileText />,
              onSelect: () => {
                setFocus(r.id);
                open("editor");
              },
            },
            "separator",
          ] as MenuItem[])),
      {
        label: favorite ? "Remove from favorites" : "Add to favorites",
        icon: <Star />,
        onSelect: () => update(ids, (l) => (l.favorite = !favorite)),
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
    ];
  }
  const selectedIds = new Set(selected);
  const isVisibleSelection =
    visible.length > 0 && visible.every((r) => selectedIds.has(r.id));
  const items = snapshot.inventory.items;
  return (
    <>
      {selected.length > 0 && (
        <div className="flex min-h-10.25 flex-wrap items-center gap-2.25 bg-pale py-0.75 pr-4.75 pl-6.5 text-xs text-purple [&_button]:hover:bg-[color-mix(in_srgb,var(--surface)_60%,transparent)]">
          <b className="mr-auto">
            {selected.length} {selected.length === 1 ? "resource" : "resources"}{" "}
            selected
          </b>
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
            aria-label="Deselect"
            title="Clear selection"
            onClick={() => setSelected([])}
          >
            <X />
          </button>
        </div>
      )}
      <div className="flex-1 overflow-auto [scrollbar-width:thin]">
        <div
          ref={header}
          style={grid}
          className={cn(
            row,
            eyebrow,
            "sticky top-0 z-1 min-h-9 cursor-default border-t bg-bg text-[10.5px]",
          )}
        >
          <input
            type="checkbox"
            aria-label="Select visible"
            title={"Select all " + visible.length + " matching resources"}
            checked={isVisibleSelection}
            onChange={() =>
              setSelected(isVisibleSelection ? [] : visible.map((r) => r.id))
            }
          />
          {columns.map(({ key, label }, index) => {
            const active = sort?.key === key;
            const direction = active
              ? sort.desc === (key === "readers")
                ? "ascending"
                : "descending"
              : "";
            return (
              <div
                key={key}
                className="relative flex items-center self-stretch"
              >
                <button
                  className={cn(
                    "-mx-1.5 inline-flex items-center gap-1 justify-self-start rounded-[5px] px-1.5 py-1 [font:inherit] [letter-spacing:inherit] [text-transform:inherit] text-inherit hover:bg-transparent hover:text-ink [&_svg]:size-3",
                    active && "text-ink",
                  )}
                  title={
                    "Sort by " +
                    label.toLowerCase() +
                    (active && sort.desc ? " · click again for scan order" : "")
                  }
                  aria-label={
                    "Sort by " +
                    label.toLowerCase() +
                    (direction ? ", sorted " + direction : "")
                  }
                  onClick={() => cycle(key)}
                >
                  <span>{label}</span>
                  {direction === "ascending" && <ArrowUp />}
                  {direction === "descending" && <ArrowDown />}
                </button>
                {(index === 0 || index === 1) && divider(index, label)}
              </div>
            );
          })}
          {resetButton}
        </div>
        {rows.slice(0, limit).map((r) => {
          const l = labels(r.id);
          const readers = readersAt(r, displayedLocation);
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
              className={cn(
                row,
                "group hover:bg-bg",
                compact && "min-h-10.5",
                selectedIds.has(r.id) && "bg-checked",
                current &&
                  "bg-pale shadow-[inset_3px_0_var(--accent)] hover:bg-pale",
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
                  <small className="mt-0.5 block truncate text-[11.5px]">
                    {r.kind === "MCP" ? "MCP server" : r.kind}
                    {active(r.id).length > 0 && (
                      <span className="ml-2">Assigned</span>
                    )}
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
                  ? "Start with a skill folder"
                  : filtered
                    ? "No matching resources"
                    : view.startsWith("group:")
                      ? "This collection is empty"
                      : "Nothing here yet"}
              </h2>
              <p>
                {!items.length
                  ? "Choose a folder containing skills or a .mcp.json file. RigRune will read it in place."
                  : filtered
                    ? "Try a different search or filter."
                    : view.startsWith("group:")
                      ? "Drag resources from another view onto this collection in the sidebar, or use Organize."
                      : "Resources appear here as you favorite, assign or organize them."}
              </p>
              <button
                className={outline}
                onClick={() =>
                  !items.length ? open("add") : navigate(filtered ? view : all)
                }
              >
                {!items.length
                  ? "Add folder"
                  : filtered
                    ? "Clear filters"
                    : "See all resources"}
                <ArrowRight />
              </button>
            </div>
          )
        )}
      </div>
    </>
  );
}
