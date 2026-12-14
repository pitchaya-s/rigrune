import { usePreferences } from "../settings/preferences";
import { RuneMark } from "../components/RuneMark";
import {
  BookMarked,
  Copy,
  History,
  Compass,
  Star,
  Layers,
  List,
  Inbox,
  Plus,
  Folder,
  FolderPlus,
  LayoutGrid,
  ChevronRight,
  ChevronDown,
  AlertTriangle,
  Link2,
  Settings,
} from "lucide-react";
import { type Open, type Navigate, type Page, all } from "./navigation";
import { type Snapshot, type Resource, toggle } from "../lib/types";
import { colorOf } from "../lib/collectionColor";
import { cn, line } from "../components/ui";

import { useState, type ReactNode } from "react";
import {
  anchorOf,
  ContextMenu,
  type MenuAnchor,
  type MenuItem,
} from "../components/ContextMenu";

const views = [all, "Inbox", "Favorites", "Assigned", "Similar names"];
const icons = [List, Inbox, Star, Link2, Copy];

const item = "my-px w-full justify-start gap-2.5 px-2.5";
const navItem = cn(
  item,
  "py-2 text-base font-[570] aria-[current]:text-ink aria-[current]:[&_svg]:text-(--rail-accent)",
);
// Library highlights its selected view instead, so only one item is filled.
const filled =
  "aria-[current]:bg-(--rail-selected) aria-[current]:shadow-[inset_2px_0_var(--rail-accent)]";
const railItem = cn(item, "py-1.75 short:py-1.25");
const chosen =
  "bg-(--rail-selected) text-ink hover:bg-(--rail-selected) [&_small]:text-(--rail-accent) [&_svg]:text-(--rail-accent)";
const count = "ml-auto tabular-nums";
const footerItem = cn(
  item,
  "relative py-1.75 text-[12.5px] text-(--rail-footer) hover:text-ink short:w-auto short:flex-1 short:justify-center short:gap-1 short:px-1",
);
const footerLabel = "short:sr-only";

export function Sidebar({
  snapshot,
  machineMenu,
  collectionMenu,
  busy,
  open,
  navigate,
  view,
  page,
  changePage,
  group,
  inView,
  selected,
  organize,
}: {
  snapshot: Snapshot;
  machineMenu: ReactNode;
  collectionMenu: (group: string) => MenuItem[];
  busy: boolean;
  open: Open;
  navigate: Navigate;
  view: string;
  page: Page;
  changePage: (page: Page) => void;
  group: string;
  inView: (r: Resource, v: string) => boolean;
  selected: string[];
  organize: (ids: string[], g: string) => void;
}) {
  const {
    counts: [counts],
  } = usePreferences();
  const [collapsed, setCollapsed] = useState<string[]>([]);
  const [target, setTarget] = useState("");
  const [menu, setMenu] = useState<MenuAnchor & { group: string }>();
  const {
    catalog: c,
    inventory: { items, warnings },
  } = snapshot;
  return (
    <aside
      inert={busy}
      className="sidebar row-[1/3] flex flex-col px-3 pt-0 pb-3 max-[1150px]:px-2 max-[1150px]:pb-2.5"
    >
      <div className="flex h-18 items-center gap-2.25 px-2.5 text-[21px] font-[720] tracking-[-0.8px] text-ink short:h-15">
        <RuneMark className="size-7.5 text-(--rail-accent)" />
        RigRune
      </div>
      {machineMenu}
      <nav
        className="border-b border-line pb-2.5 short:pb-1.5"
        aria-label="Main navigation"
      >
        <button
          className={navItem}
          aria-current={page === "library" ? "page" : undefined}
          onClick={() => changePage("library")}
        >
          <Layers />
          Library
        </button>
        <button
          className={cn(navItem, filled)}
          aria-current={page === "discover" ? "page" : undefined}
          onClick={() => changePage("discover")}
        >
          <Compass />
          Discover
        </button>
        <button
          className={cn(navItem, filled)}
          aria-current={page === "deploy" ? "page" : undefined}
          onClick={() => changePage("deploy")}
        >
          <LayoutGrid />
          Deploy &amp; sync
        </button>
      </nav>
      <div className="min-h-0 flex-1 overflow-auto [scrollbar-width:thin]">
        <h3 className="mx-2.5 mt-4 mb-1.5">Views</h3>
        {views.map((name, i) => {
          const Icon = icons[i];
          return (
            <button
              key={name}
              className={cn(
                railItem,
                page === "library" && view === name && chosen,
              )}
              onClick={() => navigate(name)}
            >
              <Icon />
              {name}
              {counts && (
                <small className={count}>
                  {items.filter((r) => inView(r, name)).length}
                </small>
              )}
            </button>
          );
        })}
        {Object.keys(c.filters).map((name) => (
          <button
            className={cn(
              railItem,
              page === "library" && view === "saved:" + name && chosen,
            )}
            key={name}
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
        <div className={line}>
          <h3 className="mx-2.5 mt-4.5 mb-1.5 short:mt-3">Collections</h3>
          <button
            className="mx-0 mt-3 mb-0 px-1.25 py-1.75 hover:bg-bg hover:text-ink short:mt-1.5 short:py-1.25"
            title="New collection"
            aria-label="New collection"
            onClick={() => open("new")}
          >
            <Plus />
          </button>
        </div>
        {c.groups.length === 0 && (
          <button
            className={cn(railItem, "text-xs font-[450] text-muted")}
            onClick={() => open("new")}
          >
            <FolderPlus />
            New collection
          </button>
        )}
        {c.groups
          .filter((g) => !collapsed.some((t) => g.startsWith(t + "/")))
          .map((g) => {
            const parts = g.split("/"),
              nested = c.groups.some((x) => x.startsWith(g + "/")),
              color = colorOf(g);
            return (
              <div
                key={g}
                className={cn(
                  "my-px flex items-center gap-0.75 rounded-md hover:bg-bg",
                  page === "library" && group === g && chosen,
                  target === g &&
                    "bg-(--rail-selected) shadow-[inset_0_0_0_1px_var(--rail-accent)]",
                )}
                style={{ paddingLeft: Math.min(50, (parts.length - 1) * 14) }}
                onContextMenu={(e) => {
                  e.preventDefault();
                  setMenu({ ...anchorOf(e), group: g });
                }}
                onDragOver={(e) => {
                  if (e.dataTransfer.types.includes("application/x-rigrune")) {
                    e.preventDefault();
                    if (target !== g) setTarget(g);
                  }
                }}
                onDragLeave={(e) => {
                  if (!e.currentTarget.contains(e.relatedTarget as Node))
                    setTarget("");
                }}
                onDrop={(e) => {
                  e.preventDefault();
                  setTarget("");
                  const id = e.dataTransfer.getData("application/x-rigrune");
                  if (items.some((r) => r.id === id))
                    organize(selected.includes(id) ? selected : [id], g);
                }}
              >
                {nested ? (
                  <button
                    className="m-0 w-3.5 flex-none justify-start gap-2 p-0 hover:bg-transparent [&_svg]:w-3.5"
                    aria-label={"Expand or collapse " + g}
                    aria-expanded={!collapsed.includes(g)}
                    onClick={() => setCollapsed(toggle(collapsed, g))}
                  >
                    {collapsed.includes(g) ? <ChevronRight /> : <ChevronDown />}
                  </button>
                ) : (
                  <span className="w-3.5 flex-none" />
                )}
                <button
                  className="m-0 w-full justify-start gap-2 py-1.75 pr-2.5 pl-0 hover:bg-transparent short:py-1.25"
                  title={g}
                  onClick={() => navigate("group:" + g)}
                >
                  <Folder color={color} fill={color + "33"} />
                  <span>{parts.at(-1)}</span>
                  {counts && (
                    <small className={count}>
                      {items.filter((r) => inView(r, "group:" + g)).length}
                    </small>
                  )}
                </button>
              </div>
            );
          })}
      </div>
      {menu && (
        <ContextMenu
          label={"Collection " + menu.group}
          at={menu}
          items={collectionMenu(menu.group)}
          onClose={() => setMenu(undefined)}
        />
      )}
      <footer className="border-t border-line pt-2 short:flex short:gap-0.5 short:pt-1.5">
        <button
          className={footerItem}
          title="Settings (Ctrl+,)"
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
              className="ml-auto size-4 short:w-3.25"
              aria-label="Interrupted operation"
            />
          )}
        </button>
        <button
          title="Scan notices"
          className={cn(footerItem, warnings.length && "text-warn")}
          onClick={() => open("issues")}
        >
          <AlertTriangle className="size-4" />
          <span className={footerLabel}>Scan notices</span>
          {warnings.length > 0 && (
            <small className={cn(count, "short:ml-0 short:text-2xs")}>
              {warnings.length}
            </small>
          )}
        </button>
      </footer>
    </aside>
  );
}
