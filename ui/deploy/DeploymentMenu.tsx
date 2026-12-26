import {
  Columns3,
  Eye,
  EyeOff,
  FoldVertical,
  MapPinOff,
  Settings2,
  UnfoldVertical,
} from "lucide-react";
import { useState, type MouseEvent } from "react";
import { CollectionFolder } from "../components/CollectionFolder";
import {
  anchorOf,
  ContextMenu,
  type MenuAnchor,
  type MenuItem,
} from "../components/ContextMenu";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import { toggle, type Target } from "../lib/types";
import { useHarnesses } from "../settings/preferences";
import { describe, type Locations } from "./DeploymentLocations";
import type { DeploymentRows } from "./deploymentRows";
import { type Station } from "./stations";

// The Display button's menu gathers every choice about what the grid shows.
// The header row's menu chooses harness columns, the first column's menu
// chooses collection rows, and a cell's menu acts on that cell.
type Menu = MenuAnchor & {
  kind: "harness" | "collection" | "cell" | "display";
  harness?: string;
  key?: string;
  group?: string;
  place?: string;
};
export function useGridMenu() {
  const [menu, setMenu] = useState<Menu>();
  function openFrom(e: MouseEvent<HTMLElement>, kind: Menu["kind"]) {
    const r = e.currentTarget.getBoundingClientRect();
    e.currentTarget.focus();
    setMenu(
      menu?.end && menu.kind === kind
        ? undefined
        : { x: r.right, y: r.bottom + 6, end: true, kind },
    );
  }
  function contextMenu(e: MouseEvent) {
    e.preventDefault();
    const target = e.target as Element;
    const at = anchorOf(e);
    const harness =
      target.closest("[data-harness]")?.getAttribute("data-harness") ??
      undefined;
    const row = target.closest("tr")?.dataset;
    const key = target.closest<HTMLElement>("[data-key]")?.dataset.key;
    if (target.closest("thead"))
      setMenu({ ...at, kind: harness ? "harness" : "collection", harness });
    else if (key)
      setMenu({ ...at, kind: "cell", key, harness, group: row?.group });
    else
      setMenu({
        ...at,
        kind: "collection",
        group: row?.group,
        place: row?.place,
      });
  }
  return { menu, setMenu, openFrom, contextMenu };
}
export function DeploymentMenu({
  menu,
  setMenu,
  model,
  locations,
  layout,
  manageHarnesses,
  setHidden,
  hiddenGroups,
  setHiddenGroups,
  grouping,
  setGrouping,
  allFolded,
  foldAll,
  onlyActive,
  setOnlyActive,
  open,
}: {
  menu: Menu;
  setMenu: (v?: Menu) => void;
  model: DeploymentRows;
  locations: Locations;
  layout: ReturnType<typeof useHarnesses>;
  manageHarnesses: () => void;
  setHidden: (v: string[]) => void;
  hiddenGroups: string[];
  setHiddenGroups: (v: string[]) => void;
  grouping: string;
  setGrouping: (v: "collection" | "location") => void;
  /** Whether every collection hides its locations, if they can. */
  allFolded?: boolean;
  foldAll: (all: boolean) => void;
  onlyActive: boolean;
  setOnlyActive: (v: boolean) => void;
  open: (station: Station, target: Target) => void;
}) {
  const { visible: columns, ordered: harnesses, hidden } = layout;
  const { inUse, visibleGroups, groups, catalogFor, targets } = model;
  const { multi, shown, show } = locations;
  function harnessItems(harness?: string): MenuItem[] {
    const items: MenuItem[] = [];
    if (harness)
      items.push(
        {
          label: "Hide " + harness,
          icon: <EyeOff />,
          disabled: columns.length < 2,
          onSelect: () => setHidden([...hidden, harness]),
        },
        "separator",
      );
    items.push(
      {
        label: "Manage harnesses and order…",
        icon: <Settings2 />,
        onSelect: manageHarnesses,
      },
      {
        label: "Show all harnesses",
        icon: <Eye />,
        disabled: !hidden.length,
        onSelect: () => setHidden([]),
      },
      {
        label: "Show only harnesses in use",
        icon: <Columns3 />,
        disabled:
          !harnesses.some((h) => inUse.has(h.name)) ||
          (columns.length === inUse.size &&
            columns.every((h) => inUse.has(h.name))),
        onSelect: () =>
          setHidden(
            harnesses.map((h) => h.name).filter((name) => !inUse.has(name)),
          ),
      },
      "separator",
      { heading: "Harnesses" },
      ...harnesses.map(({ name }): MenuItem => ({
        label: name,
        icon: <HarnessLogo name={name} />,
        checked: !hidden.includes(name),
        disabled: !hidden.includes(name) && columns.length < 2,
        keepOpen: true,
        onSelect: () => setHidden(toggle(hidden, name)),
      })),
    );
    return items;
  }
  const hideGroup = (group: string): MenuItem => ({
    label: "Hide " + group.split("/").at(-1),
    icon: <EyeOff />,
    disabled: visibleGroups.length < 2,
    onSelect: () => setHiddenGroups([...hiddenGroups, group]),
  });
  function collectionItems(group?: string, key?: string): MenuItem[] {
    const items: MenuItem[] = [];
    if (group) items.push(hideGroup(group));
    const p = multi && shown.find((x) => x.key === key);
    if (p)
      items.push({
        label: "Remove " + describe(p) + " from view",
        icon: <MapPinOff />,
        onSelect: () => show([p.key], false),
      });
    if (items.length) items.push("separator");
    items.push(
      {
        label: "Show all collections",
        icon: <Eye />,
        disabled: visibleGroups.length === groups.length,
        onSelect: () => setHiddenGroups([]),
      },
      "separator",
      { heading: "Collections" },
      ...groups.map((g): MenuItem => {
        const off = hiddenGroups.includes(g);
        return {
          label: g,
          icon: <CollectionFolder name={g} catalog={catalogFor(g)} />,
          checked: !off,
          disabled: !off && visibleGroups.length < 2,
          keepOpen: true,
          onSelect: () => setHiddenGroups(toggle(hiddenGroups, g)),
        };
      }),
    );
    return items;
  }
  function displayItems(): MenuItem[] {
    return [
      ...(multi
        ? [
            { heading: "Group rows by" },
            ...(["collection", "location"] as const).map((g) => ({
              label: g === "collection" ? "Collection" : "Location",
              checked: grouping === g,
              keepOpen: true,
              onSelect: () => setGrouping(g),
            })),
            ...(allFolded === undefined
              ? []
              : [
                  {
                    label: allFolded
                      ? "Expand all collections"
                      : "Collapse all collections",
                    icon: allFolded ? <UnfoldVertical /> : <FoldVertical />,
                    onSelect: () => foldAll(!allFolded),
                  },
                ]),
            "separator" as const,
          ]
        : []),
      {
        label: "Only deployed collections",
        checked: onlyActive,
        keepOpen: true,
        onSelect: () => setOnlyActive(!onlyActive),
      },
      ...(visibleGroups.length < groups.length
        ? [
            {
              label:
                "Show " +
                (groups.length - visibleGroups.length) +
                " hidden " +
                (groups.length - visibleGroups.length === 1
                  ? "collection"
                  : "collections"),
              icon: <Eye />,
              onSelect: () => setHiddenGroups([]),
            },
          ]
        : []),
      "separator",
      ...harnessItems(),
    ];
  }
  function cellItems(key: string, harness?: string, group?: string) {
    const items: MenuItem[] = [];
    const spot = targets.get(key);
    if (spot)
      items.push(
        {
          label: spot.active ? "Deployment details…" : "Deploy with options…",
          icon: <Settings2 />,
          onSelect: () => open(spot.station, spot.target),
        },
        "separator",
      );
    if (harness)
      items.push({
        label: "Hide " + harness,
        icon: <EyeOff />,
        disabled: columns.length < 2,
        onSelect: () => setHidden([...hidden, harness]),
      });
    if (group) items.push(hideGroup(group));
    return items;
  }
  function menuItems(m: Menu) {
    if (m.kind === "cell") return cellItems(m.key!, m.harness, m.group);
    if (m.kind === "display") return displayItems();
    if (m.kind === "collection") return collectionItems(m.group, m.place);
    return harnessItems(m.harness);
  }
  return (
    <ContextMenu
      label={
        menu.kind === "cell"
          ? "Cell actions"
          : menu.kind === "collection"
            ? "Collection rows"
            : menu.kind === "display"
              ? "Display"
              : "Harness columns"
      }
      at={menu}
      items={menuItems(menu)}
      onClose={() => setMenu(undefined)}
    />
  );
}
