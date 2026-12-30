import { CollectionNameInput } from "../library/CollectionNameInput";
import { Pane, PaneHeading, PaneItem } from "../components/Pane";
import { SearchBox } from "../components/SearchBox";
import { CollectionFolder } from "../components/CollectionFolder";
import { isStrings, useStored } from "../lib/stored";
import { useClosedFolders, usePreferences } from "../settings/preferences";
import { dragLabel } from "../components/dragLabel";
import {
  BookMarked,
  CircleDashed,
  Copy,
  EqualApproximately,
  GitBranch,
  Server,
  Star,
  List,
  Inbox,
  Plus,
  FolderPlus,
  Folders,
  FoldVertical,
  UnfoldVertical,
  ArrowDown,
  ArrowUp,
  ChevronRight,
  Link2,
} from "lucide-react";
import { type Open, type Navigate, type Page, all } from "./navigation";
import {
  collectionSorts,
  depthOf,
  folderOf,
  folders,
  foldersOf,
  inOpenFolder,
  leafOf,
  openable,
  pinOf,
  siblings,
} from "../lib/collections";
import { useRows } from "../components/useRows";
import { type Snapshot, type Resource, toggle } from "../lib/types";
import { cn, headerButton, sidebarItem } from "../components/ui";

import { useEffect, useState, type DragEvent, type ReactNode } from "react";
import {
  anchorOf,
  ContextMenu,
  MenuButton,
  type MenuAnchor,
  type MenuItem,
} from "../components/ContextMenu";

const mcp = "MCP servers";
const views = {
  [all]: List,
  Inbox,
  Favorites: Star,
  Deployed: Link2,
  [mcp]: Server,
  Unused: CircleDashed,
  Duplicates: Copy,
  "Similar names": EqualApproximately,
};
const optional = ["Deployed", "Unused", "Duplicates", "Similar names"];

const collectionType = "application/x-rigrune-collection";
const dropHighlight = {
  into: "bg-selected shadow-[inset_0_0_0_1px_var(--purple)]",
  before: "shadow-[0_-2px_0_var(--purple)]",
  after: "shadow-[0_2px_0_var(--purple)]",
};
// No collection can be called this.
const pinnedHeading = "/pinned";
type Drop = { on: string; how: keyof typeof dropHighlight };

/** The sidebar of the library: its views, then every collection. */
export function Sidebar({
  snapshot,
  collectionMenu,
  open,
  navigate,
  view,
  page,
  changePage,
  inView,
  sizes,
  selected,
  organize,
  moveCollection,
  pinCollection,
  orderCollections,
}: {
  snapshot: Snapshot;
  collectionMenu: (group: string) => MenuItem[];
  open: Open;
  navigate: Navigate;
  view: string;
  page: Page;
  changePage: (page: Page) => void;
  /** What each view shows, and how many are in each collection. */
  inView: (view: string) => Resource[];
  sizes: Map<string, number>;
  selected: string[];
  moveCollection: (from: string, to: string) => void;
  pinCollection: (name: string, on: boolean) => void;
  orderCollections: (groups: string[]) => void;
  organize: (ids: string[], g: string) => void;
}) {
  const {
    counts: [counts],
    collectionSort: [sort, setSort],
  } = usePreferences();
  const activeView =
    page === "library" ? view : page === "mcp" ? mcp : undefined;
  const [query, setQuery] = useState("");
  const [closedSections, setClosedSections] = useStored<string[]>(
    "sidebar:closed-sections",
    [],
    isStrings,
  );
  const parents = folders(snapshot.catalog.groups);
  const openables = openable(snapshot.catalog);
  const [collapsed, setCollapsed] = useClosedFolders(snapshot.catalog.groups);
  const [target, setTarget] = useState<Drop>();
  const [dragging, setDragging] = useState("");
  const [renaming, setRenaming] = useState("");
  const [menu, setMenu] = useState<MenuAnchor & { group: string }>();
  const {
    catalog: c,
    inventory: { items },
  } = snapshot;
  // Open the folder of a collection that was opened from somewhere else.
  const opened = activeView?.startsWith("group:") ? activeView.slice(6) : "";
  useEffect(() => {
    const above = foldersOf(opened);
    if (collapsed.some((g) => above.includes(g)))
      setCollapsed(collapsed.filter((g) => !above.includes(g)));
  }, [opened]);
  const isPinned = (g: string) => !!c.pinned?.includes(g);
  const pinned = c.groups.filter((g) => pinOf(c, g));
  const loose = c.groups.filter((g) => !pinOf(c, g));
  /** Put one beside another in the custom order. */
  function reorder(g: string, beside: string, after: boolean) {
    const list = c.groups.filter((other) => other !== g);
    list.splice(list.indexOf(beside) + (after ? 1 : 0), 0, g);
    orderCollections(list);
  }
  function menuOf(g: string): MenuItem[] {
    const [first, pin, ...rest] = collectionMenu(g);
    const near = siblings(c, g);
    const at = near.indexOf(g);
    const step = (by: number, label: string, icon: ReactNode): MenuItem => ({
      label,
      icon,
      disabled: !near[at + by],
      onSelect: () => reorder(g, near[at + by], by > 0),
    });
    const order = [
      step(-1, "Move up", <ArrowUp />),
      step(1, "Move down", <ArrowDown />),
    ];
    return [first, pin, ...(sort === "custom" ? order : []), ...rest];
  }
  const allClosed = parents.every((g) => collapsed.includes(g));
  const options: MenuItem[] = [
    { heading: "Sort by" },
    ...collectionSorts.map(({ value, label }) => ({
      label,
      checked: sort === value,
      onSelect: () => {
        // Start from the order on screen.
        if (value === "custom" && !c.order?.length) orderCollections(c.groups);
        setSort(value);
      },
    })),
    "separator",
    {
      label: "New folder…",
      icon: <Folders />,
      onSelect: () => open("folder"),
    },
    ...(parents.length
      ? [
          {
            label: allClosed ? "Expand all folders" : "Collapse all folders",
            icon: allClosed ? <UnfoldVertical /> : <FoldVertical />,
            onSelect: () => setCollapsed(allClosed ? [] : parents),
          },
        ]
      : []),
  ];
  function sectionHeading(name: "Pinned" | "Collections") {
    const expanded = !closedSections.includes(name);
    return (
      <button
        className="-ml-2 min-h-0 w-full justify-start gap-1 rounded-sm py-0.5 pr-1 pl-0.5 text-xs font-medium text-muted hover:bg-transparent hover:text-ink"
        aria-expanded={expanded}
        onClick={() => setClosedSections(toggle(closedSections, name))}
      >
        <ChevronRight
          className={cn(
            "size-3! shrink-0 motion-safe:transition-transform",
            expanded && "rotate-90",
          )}
        />
        <span>
          {name === "Collections" && isPinned(dragging)
            ? "Unpin"
            : name === "Collections" && dragging.includes("/")
              ? "Move to top level"
              : name}
        </span>
      </button>
    );
  }
  // The empty path is the top level, available on the Collections heading.
  function dropTarget(parent: string) {
    const leaf = leafOf(dragging);
    const destination = parent ? parent + "/" + leaf : leaf;
    const unpin = !parent && isPinned(dragging);
    const canMove =
      dragging &&
      parent !== dragging &&
      !parent.startsWith(dragging + "/") &&
      (unpin || destination !== dragging);
    const beside =
      !!parent &&
      sort === "custom" &&
      dragging !== parent &&
      siblings(c, parent).includes(dragging);
    // In the custom order, the edges of a row put a collection beside it.
    function how(e: DragEvent<HTMLDivElement>): Drop["how"] | undefined {
      const { top, height } = e.currentTarget.getBoundingClientRect();
      const at = (e.clientY - top) / height;
      const shut = !parents.includes(parent) || collapsed.includes(parent);
      if (beside && at < 0.3) return "before";
      if (beside && at > 0.7 && shut) return "after";
      return canMove ? "into" : undefined;
    }
    return {
      onDragOver(e: DragEvent<HTMLDivElement>) {
        const { types } = e.dataTransfer;
        const place = types.includes(collectionType)
          ? how(e)
          : parent && types.includes("application/x-rigrune")
            ? "into"
            : undefined;
        if (!place) return setTarget(undefined);
        if (types.includes(collectionType)) e.dataTransfer.dropEffect = "move";
        e.preventDefault();
        if (target?.on !== parent || target.how !== place)
          setTarget({ on: parent, how: place });
      },
      onDragLeave(e: DragEvent<HTMLDivElement>) {
        if (!e.currentTarget.contains(e.relatedTarget as Node))
          setTarget(undefined);
      },
      onDrop(e: DragEvent<HTMLDivElement>) {
        e.preventDefault();
        setTarget(undefined);
        if (e.dataTransfer.getData(collectionType) === dragging && dragging) {
          const place = how(e);
          setDragging("");
          if (place === "before" || place === "after")
            reorder(dragging, parent, place === "after");
          else if (place && unpin) pinCollection(dragging, false);
          else if (place) {
            setCollapsed(collapsed.filter((path) => path !== parent));
            moveCollection(dragging, destination);
          }
          return;
        }
        const id = e.dataTransfer.getData("application/x-rigrune");
        if (parent && items.some((r) => r.id === id))
          organize(selected.includes(id) ? selected : [id], parent);
      },
    };
  }
  const pinTarget = {
    onDragOver(e: DragEvent<HTMLDivElement>) {
      if (!dragging || isPinned(dragging)) return;
      e.preventDefault();
      e.dataTransfer.dropEffect = "move";
      setTarget({ on: pinnedHeading, how: "into" });
    },
    onDragLeave: () => setTarget(undefined),
    onDrop(e: DragEvent<HTMLDivElement>) {
      e.preventDefault();
      setTarget(undefined);
      setDragging("");
      if (dragging) pinCollection(dragging, true);
    },
  };
  /** A row in the tree, or in the flat list of what a search found. */
  function collectionRow(g: string, row: number, found?: boolean) {
    const folder = found && folderOf(g);
    return (
      <div
        key={g}
        data-row={row}
        className={cn(
          "my-px flex items-center rounded-md pl-1 hover:bg-bg",
          activeView === "group:" + g && "bg-selected hover:bg-selected",
          dragging === g && "opacity-50",
          target?.on === g && dropHighlight[target.how],
        )}
        style={
          found
            ? undefined
            : { paddingLeft: 4 + Math.min(50, depthOf(c, g) * 16) }
        }
        onContextMenu={(e) => {
          e.preventDefault();
          setMenu({ ...anchorOf(e), group: g });
        }}
        {...dropTarget(g)}
      >
        {found ? null : openables.has(g) ? (
          <button
            className="m-0 w-4.5 flex-none justify-center self-stretch p-0 text-muted hover:bg-transparent hover:text-ink"
            aria-label={"Expand or collapse " + g}
            aria-expanded={!collapsed.includes(g)}
            onClick={() => setCollapsed(toggle(collapsed, g))}
          >
            <ChevronRight
              className={cn(
                "size-2.5! [transition:rotate_0.15s]",
                !collapsed.includes(g) && "rotate-90",
              )}
            />
          </button>
        ) : (
          <span className="w-4.5 flex-none" />
        )}
        {renaming === g ? (
          <CollectionNameInput
            path={g}
            rename={moveCollection}
            close={() => setRenaming("")}
            className="flex-1"
          />
        ) : (
          <button
            draggable
            onDragStart={(e) => {
              e.dataTransfer.effectAllowed = "move";
              e.dataTransfer.setData(collectionType, g);
              dragLabel(e, e.currentTarget);
              setDragging(g);
            }}
            onDragEnd={() => {
              setDragging("");
              setTarget(undefined);
            }}
            onDoubleClick={() => setRenaming(g)}
            onKeyDown={(e) => {
              if (e.key === "F2") {
                e.preventDefault();
                setRenaming(g);
              }
            }}
            className={cn(
              "m-0 flex-1 justify-start gap-2.5 py-1.5 pr-3 pl-0.5 font-normal hover:bg-transparent hover:text-ink aria-[current]:font-medium aria-[current]:text-ink short:py-1",
              found && "pl-2",
            )}
            title={g}
            aria-current={activeView === "group:" + g ? "page" : undefined}
            onClick={() => navigate("group:" + g)}
          >
            <CollectionFolder name={g} catalog={c} />
            <span className="min-w-0 flex-1">
              {leafOf(g)}
              {folder && <small className="ml-1.5">{folder}</small>}
            </span>
            {counts && (
              <small className="shrink-0 tabular-nums">
                {sizes.get(g) ?? 0}
              </small>
            )}
          </button>
        )}
      </div>
    );
  }
  const shown = (g: string) => inOpenFolder(c, g, collapsed);
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  const starts = (g: string) => leafOf(g).toLowerCase().startsWith(words[0]);
  const found = words.length
    ? c.groups
        .filter((g) => words.every((word) => g.toLowerCase().includes(word)))
        .sort((a, b) => Number(starts(b)) - Number(starts(a)))
    : [];
  const newCollection = () => {
    if (closedSections.includes("Collections"))
      setClosedSections(toggle(closedSections, "Collections"));
    open("new");
  };
  return (
    <>
      <Pane
        title="Library"
        action={
          <button
            className={headerButton}
            title="New collection"
            aria-label="New collection"
            onClick={newCollection}
          >
            <Plus />
          </button>
        }
        above={
          c.groups.length > 8 && (
            <form
              className="shrink-0 px-3 pb-2.5"
              onSubmit={(e) => {
                e.preventDefault();
                if (found[0]) navigate("group:" + found[0]);
              }}
            >
              <SearchBox
                className="mr-0 max-w-none"
                label="Find a collection"
                value={query}
                onChange={setQuery}
              />
            </form>
          )
        }
      >
        {words.length > 0 ? (
          found.length ? (
            <CollectionRows
              groups={found}
              row={(g, i) => collectionRow(g, i, true)}
            />
          ) : (
            <p className="mx-3 my-1">No collection has that name.</p>
          )
        ) : (
          <>
            {Object.entries(views).map(([name, Icon]) => {
              const size = inView(name).length;
              // Views that only fill up in some libraries stay out of the way.
              if (!size && optional.includes(name) && activeView !== name)
                return null;
              return (
                <PaneItem
                  key={name}
                  icon={<Icon />}
                  label={name}
                  count={counts ? size : undefined}
                  current={activeView === name}
                  onClick={() =>
                    name === mcp ? changePage("mcp") : navigate(name)
                  }
                />
              );
            })}
            <PaneItem
              icon={<GitBranch />}
              label="Git sync"
              current={page === "sync"}
              onClick={() => changePage("sync")}
            />
            {Object.keys(c.filters).map((name) => (
              <PaneItem
                key={name}
                icon={<BookMarked />}
                label={name}
                title={name}
                count={counts ? inView("saved:" + name).length : undefined}
                current={activeView === "saved:" + name}
                onClick={() => navigate("saved:" + name)}
              />
            ))}
            {pinned.length > 0 && (
              <>
                <div
                  className={cn(
                    "rounded-md",
                    target?.on === pinnedHeading && dropHighlight.into,
                  )}
                  {...pinTarget}
                >
                  <PaneHeading>{sectionHeading("Pinned")}</PaneHeading>
                </div>
                {!closedSections.includes("Pinned") && (
                  <CollectionRows
                    groups={pinned.filter(shown)}
                    opened={opened}
                    dragging={dragging}
                    row={collectionRow}
                  />
                )}
              </>
            )}
            <div
              className={cn(
                "rounded-md",
                target?.on === "" && dropHighlight.into,
              )}
              {...dropTarget("")}
            >
              <PaneHeading
                action={
                  c.groups.length > 0 && (
                    <MenuButton
                      label="Sort and folders"
                      menu="Sort and folders"
                      items={options}
                      end
                      className="m-0 min-h-0 px-1.5 py-1 text-muted hover:bg-bg hover:text-ink"
                    />
                  )
                }
              >
                {sectionHeading("Collections")}
              </PaneHeading>
            </div>
            {!closedSections.includes("Collections") &&
              (c.groups.length ? (
                <CollectionRows
                  groups={loose.filter(shown)}
                  opened={opened}
                  dragging={dragging}
                  row={collectionRow}
                />
              ) : (
                <button className={sidebarItem} onClick={newCollection}>
                  <FolderPlus />
                  <span>New collection</span>
                </button>
              ))}
          </>
        )}
      </Pane>
      {menu && (
        <ContextMenu
          label={"Collection " + menu.group}
          at={menu}
          items={menuOf(menu.group)}
          onClose={() => setMenu(undefined)}
        />
      )}
    </>
  );
}

/** A library can have a thousand collections. */
function CollectionRows({
  groups,
  opened = "",
  dragging = "",
  row,
}: {
  groups: string[];
  /** Scrolls into view when it opens. */
  opened?: string;
  /** Dragging ends if its row goes away. */
  dragging?: string;
  row: (group: string, index: number) => ReactNode;
}) {
  const { list, shown, space, reveal } = useRows(
    groups.length,
    32,
    dragging ? groups.indexOf(dragging) : -1,
  );
  const at = opened ? groups.indexOf(opened) : -1;
  useEffect(() => {
    if (at >= 0) reveal(at);
  }, [opened, at >= 0]);
  return (
    <div ref={list} style={space}>
      {shown.map((i) => row(groups[i], i))}
    </div>
  );
}
