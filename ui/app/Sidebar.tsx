import { CollectionNameInput } from "../library/CollectionNameInput";
import { NavigationButton } from "../components/WorkspacePanels";
import { CollectionFolder } from "../components/CollectionFolder";
import { isStrings, useStored } from "../lib/stored";
import { waiting } from "../deploy/updates";
import {
  useClosedFolders,
  useHarnesses,
  usePreferences,
} from "../settings/preferences";
import { dragLabel } from "../components/dragLabel";
import { RuneMark } from "../components/RuneMark";
import {
  BookMarked,
  CircleDashed,
  Copy,
  EqualApproximately,
  History,
  Server,
  Compass,
  ChartNoAxesCombined,
  Star,
  List,
  Inbox,
  Plus,
  Search,
  FolderPlus,
  Folders,
  FoldVertical,
  UnfoldVertical,
  ArrowDown,
  ArrowUp,
  LayoutGrid,
  MessagesSquare,
  ChevronRight,
  AlertTriangle,
  Link2,
  Settings,
} from "lucide-react";
import { type Open, type Navigate, type Page, all } from "./navigation";
import { notices } from "./scanNotices";
import {
  collectionSorts,
  depthOf,
  folders,
  foldersOf,
  inOpenFolder,
  leafOf,
  openable,
  pinOf,
  siblings,
} from "../lib/collections";
import { shortcut } from "../lib/shortcuts";
import { type Snapshot, type Resource, toggle } from "../lib/types";
import { cn, line, sidebar, sidebarItem as railItem } from "../components/ui";

import {
  useEffect,
  useMemo,
  useRef,
  useState,
  type DragEvent,
  type ReactNode,
} from "react";
import {
  anchorOf,
  ContextMenu,
  MenuButton,
  type MenuAnchor,
  type MenuItem,
} from "../components/ContextMenu";

const views = [
  all,
  "Inbox",
  "Favorites",
  "Deployed",
  "Unused",
  "Duplicates",
  "Similar names",
];
const optional = ["Deployed", "Unused", "Duplicates", "Similar names"];
const icons = [
  List,
  Inbox,
  Star,
  Link2,
  CircleDashed,
  Copy,
  EqualApproximately,
];

const item = "my-px w-full justify-start gap-2.5 px-2.5";
const navItem = cn(
  item,
  "py-2 text-sm leading-4.5 font-medium aria-[current]:text-ink aria-[current]:[&_svg]:text-(--rail-accent)",
  "aria-[current]:bg-(--rail-selected)",
);
const chosen =
  "bg-(--rail-selected) text-ink hover:bg-(--rail-selected) [&_small]:text-(--rail-accent) [&_svg]:text-(--rail-accent)";
const count = "ml-auto shrink-0 tabular-nums";
const footerItem = cn(
  item,
  "relative w-auto flex-1 justify-center gap-1.75 px-1 py-1.75 text-xs text-(--rail-footer) hover:text-ink",
);
const collectionType = "application/x-rigrune-collection";
const dropHighlight = {
  into: "bg-(--rail-selected) shadow-[inset_0_0_0_1px_var(--rail-accent)]",
  before: "shadow-[0_-2px_0_var(--rail-accent)]",
  after: "shadow-[0_2px_0_var(--rail-accent)]",
};
// No collection can be called this.
const pinnedHeading = "/pinned";
type Drop = { on: string; how: keyof typeof dropHighlight };

export function Sidebar({
  snapshot,
  machineMenu,
  collectionMenu,
  busy,
  find,
  open,
  navigate,
  view,
  page,
  changePage,
  inView,
  selected,
  organize,
  moveCollection,
  pinCollection,
  orderCollections,
}: {
  snapshot: Snapshot;
  machineMenu: ReactNode;
  collectionMenu: (group: string) => MenuItem[];
  busy: boolean;
  find: () => void;
  open: Open;
  navigate: Navigate;
  view: string;
  page: Page;
  changePage: (page: Page) => void;
  inView: (r: Resource, v: string) => boolean;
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
  const activeView = page === "library" ? view : undefined;
  const { enabled } = useHarnesses(snapshot.harnesses);
  const updates = waiting(snapshot, enabled).length;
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
  const warnings = notices(snapshot.inventory.warnings, snapshot.home);
  // Open the folder of a collection that was opened from somewhere else.
  const opened = activeView?.startsWith("group:") ? activeView.slice(6) : "";
  useEffect(() => {
    const above = foldersOf(opened);
    if (collapsed.some((g) => above.includes(g)))
      setCollapsed(collapsed.filter((g) => !above.includes(g)));
  }, [opened]);
  const openedRow = useRef<HTMLDivElement>(null);
  const listed = inOpenFolder(snapshot.catalog, opened, collapsed);
  useEffect(() => {
    if (listed) openedRow.current?.scrollIntoView({ block: "nearest" });
  }, [opened, listed]);
  const isPinned = (g: string) => !!c.pinned?.includes(g);
  const pinned = c.groups.filter((g) => pinOf(c, g));
  const loose = c.groups.filter((g) => !pinOf(c, g));
  const sizes = useMemo(() => {
    const ids = new Set(items.map((r) => r.id));
    return new Map(
      Object.entries(snapshot.memberships).map(([g, rows]) => [
        g,
        Object.keys(rows).filter((id) => ids.has(id)).length,
      ]),
    );
  }, [snapshot]);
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
  function sectionHeading(name: "Library" | "Pinned" | "Collections") {
    const expanded = !closedSections.includes(name);
    return (
      <h3 className="m-0 min-w-0 flex-1">
        <button
          className="w-full justify-start gap-1.5 px-2.5 py-1 text-xs font-semibold hover:text-ink"
          aria-expanded={expanded}
          onClick={() => setClosedSections(toggle(closedSections, name))}
        >
          <ChevronRight
            className={cn(
              "size-3.5! shrink-0 motion-safe:transition-transform",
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
      </h3>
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
  function collectionRow(g: string) {
    return (
      <div
        key={g}
        ref={opened === g ? openedRow : undefined}
        className={cn(
          "my-px flex items-center rounded-md hover:bg-bg",
          activeView === "group:" + g && chosen,
          dragging === g && "opacity-50",
          target?.on === g && dropHighlight[target.how],
        )}
        style={{ paddingLeft: Math.min(50, depthOf(c, g) * 16) }}
        onContextMenu={(e) => {
          e.preventDefault();
          setMenu({ ...anchorOf(e), group: g });
        }}
        {...dropTarget(g)}
      >
        {openables.has(g) ? (
          <button
            className="m-0 -ml-2 w-4.5 flex-none justify-center self-stretch p-0 text-muted hover:bg-transparent hover:text-ink"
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
          <span className="w-2.5 flex-none" />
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
            className="m-0 flex-1 justify-start gap-2.5 py-1.75 pr-2.5 pl-0 hover:bg-transparent short:py-1.25"
            title={g}
            aria-current={activeView === "group:" + g ? "page" : undefined}
            onClick={() => navigate("group:" + g)}
          >
            <CollectionFolder name={g} catalog={c} />
            <span>{leafOf(g)}</span>
            {counts && <small className={count}>{sizes.get(g) ?? 0}</small>}
          </button>
        )}
      </div>
    );
  }
  const shown = (g: string) => inOpenFolder(c, g, collapsed);
  // Scan notices need the room that the names take in a narrow sidebar.
  const footerLabel = warnings.length ? "@max-[200px]:sr-only" : "";
  return (
    <aside inert={busy} className={cn(sidebar, "@container h-full")}>
      <div className="grid h-15 shrink-0 grid-cols-[32px_minmax(0,1fr)_auto] items-center gap-1 @max-[186px]:grid-cols-[minmax(0,1fr)_auto]">
        <RuneMark className="size-6 justify-self-center @max-[186px]:hidden text-(--rail-accent)" />
        {machineMenu}
        <NavigationButton inside />
      </div>
      <nav
        className="border-b border-line pb-2.5 short:pb-1.5"
        aria-label="Main navigation"
      >
        <button className={navItem} onClick={find}>
          <Search />
          <span>Go to…</span>
          <kbd className="ml-auto border-0 bg-transparent p-0 font-normal text-muted">
            {shortcut("K")}
          </kbd>
        </button>
        <button
          className={navItem}
          aria-current={page === "discover" ? "page" : undefined}
          onClick={() => changePage("discover")}
        >
          <Compass />
          <span>Discover</span>
        </button>
        <button
          className={navItem}
          aria-current={page === "mcp" ? "page" : undefined}
          onClick={() => changePage("mcp")}
        >
          <Server /> <span>MCP servers</span>
        </button>
        <button
          className={navItem}
          aria-current={
            page === "sessions" || page === "memory" ? "page" : undefined
          }
          onClick={() => page !== "memory" && changePage("sessions")}
        >
          <MessagesSquare /> <span>Sessions &amp; memory</span>
        </button>
        <button
          className={navItem}
          aria-current={page === "usage" ? "page" : undefined}
          onClick={() => changePage("usage")}
        >
          <ChartNoAxesCombined /> <span>Usage &amp; accounts</span>
        </button>
        <button
          className={navItem}
          aria-current={page === "deploy" ? "page" : undefined}
          onClick={() => changePage("deploy")}
        >
          <LayoutGrid />
          <span>Deploy &amp; sync</span>
          {updates > 0 && (
            <small
              className={cn(count, "text-warn")}
              title={
                updates === 1
                  ? "1 deployment has an update"
                  : updates + " deployments have updates"
              }
            >
              {updates}
              <span className="sr-only">
                {updates === 1 ? " update" : " updates"}
              </span>
            </small>
          )}
        </button>
      </nav>
      <div className="-ml-2 min-h-0 flex-1 overflow-auto pl-2 [scrollbar-width:thin]">
        <div className="mt-3 mb-0.5">{sectionHeading("Library")}</div>
        <div hidden={closedSections.includes("Library")}>
          {views.map((name, i) => {
            const Icon = icons[i];
            const size = items.filter((r) => inView(r, name)).length;
            // Views that only fill up in some libraries stay out of the way.
            if (!size && optional.includes(name) && activeView !== name)
              return null;
            return (
              <button
                key={name}
                title={name}
                aria-current={activeView === name ? "page" : undefined}
                className={cn(railItem, activeView === name && chosen)}
                onClick={() => navigate(name)}
              >
                <Icon />
                <span>{name}</span>
                {counts && <small className={count}>{size}</small>}
              </button>
            );
          })}
          {Object.keys(c.filters).map((name) => (
            <button
              aria-current={activeView === "saved:" + name ? "page" : undefined}
              className={cn(railItem, activeView === "saved:" + name && chosen)}
              key={name}
              title={name}
              onClick={() => navigate("saved:" + name)}
            >
              <BookMarked />
              <span>{name}</span>
              {counts && (
                <small className={count}>
                  {items.filter((r) => inView(r, "saved:" + name)).length}
                </small>
              )}
            </button>
          ))}
        </div>
        {pinned.length > 0 && (
          <>
            <div
              className={cn(
                "mt-3 mb-0.5 rounded-md short:mt-1.5",
                target?.on === pinnedHeading && dropHighlight.into,
              )}
              {...pinTarget}
            >
              {sectionHeading("Pinned")}
            </div>
            <div hidden={closedSections.includes("Pinned")}>
              {pinned.filter(shown).map(collectionRow)}
            </div>
          </>
        )}
        <div
          className={cn(
            line,
            "mt-3 rounded-md short:mt-1.5",
            target?.on === "" && dropHighlight.into,
          )}
          {...dropTarget("")}
        >
          {sectionHeading("Collections")}
          {c.groups.length > 0 && (
            <MenuButton
              label="Sort and folders"
              menu="Sort and folders"
              items={options}
              end
              className="m-0 px-1.25 py-1.75 hover:bg-bg short:py-1.25"
            />
          )}
          {c.groups.length > 0 && (
            <button
              className="m-0 shrink-0 px-1.25 py-1.75 hover:bg-bg hover:text-ink short:py-1.25"
              title="New collection"
              aria-label="New collection"
              onClick={() => {
                if (closedSections.includes("Collections"))
                  setClosedSections(toggle(closedSections, "Collections"));
                open("new");
              }}
            >
              <Plus />
            </button>
          )}
        </div>
        <div hidden={closedSections.includes("Collections")}>
          {c.groups.length === 0 && (
            <button className={railItem} onClick={() => open("new")}>
              <FolderPlus />
              <span>New collection</span>
            </button>
          )}
          {loose.filter(shown).map(collectionRow)}
        </div>
      </div>
      {menu && (
        <ContextMenu
          label={"Collection " + menu.group}
          at={menu}
          items={menuOf(menu.group)}
          onClose={() => setMenu(undefined)}
        />
      )}
      <footer className="flex gap-0.5 border-t border-line pt-1.5">
        <button
          className={footerItem}
          title={`Settings (${shortcut(",")})`}
          aria-label="Settings"
          onClick={() => open("settings")}
        >
          <Settings className="size-4" />
          <span className={footerLabel}>Settings</span>
        </button>
        <button
          title={
            snapshot.history?.pending
              ? "History · interrupted operation"
              : "History"
          }
          className={cn(footerItem, snapshot.history?.pending && "text-warn")}
          onClick={() => open("history")}
        >
          <History className="size-4" />
          <span className={footerLabel}>History</span>
          {snapshot.history?.pending && (
            <AlertTriangle
              className="size-4 w-3.25"
              aria-label="Interrupted operation"
            />
          )}
        </button>
        {warnings.length > 0 && (
          <button
            title="Scan notices"
            className={cn(footerItem, "text-warn")}
            onClick={() => open("issues")}
          >
            <AlertTriangle className="size-4" />
            <span className="sr-only">Scan notices</span>
            <small className={cn(count, "ml-0 text-2xs")}>
              {warnings.length}
            </small>
          </button>
        )}
      </footer>
    </aside>
  );
}
