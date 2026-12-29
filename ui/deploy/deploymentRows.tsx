import {
  ChevronDown,
  ChevronRight,
  FolderCode,
  FolderX,
  House,
  Monitor,
  Server,
} from "lucide-react";
import type { RefObject } from "react";
import { type ReactNode } from "react";
import { CollectionFolder } from "../components/CollectionFolder";
import { cn } from "../components/ui";
import {
  foldersOf,
  folderOf,
  inOpenFolder,
  leafOf,
  openable,
  pinOf,
  sortCollections,
  type CollectionSort,
} from "../lib/collections";
import { inSentence } from "../lib/hosts";
import type { Activity } from "../library/activity";
import { toggle, type Target } from "../lib/types";
import { Cell, MarkIcon, stages } from "./Cell";
import {
  describe,
  where,
  type Locations,
  missing,
  type Place,
} from "./DeploymentLocations";
import { marks, type Looks, type Mark } from "./looks";
import { label, rowKey, type Row, type Station } from "./stations";
import { gridRowHead, groupHead, tone as toneClass } from "./styles";

// Grid cells. A cell is on, changed, off or staged; a cell another location
// already provides shows where it comes from.
const gridCell = "border-b border-hairline bg-surface p-1 text-left";
const unavailable =
  "border-b border-hairline bg-transparent bg-[image:repeating-linear-gradient(135deg,transparent_0_8px,color-mix(in_srgb,var(--line)_60%,transparent)_8px_9px)] p-1 text-left text-muted italic";
// Rows keep clear of the sticky header and the staged-changes tray when
// scrolled into view.
const row = "[scroll-margin-block:56px_96px]";
// The first column is as wide as its labels need.
// The row of a collection above its locations, which opens and closes them.
const collectionRow =
  "group/row cursor-pointer [tbody+tbody>&>*]:border-t [&:hover>*]:bg-pale";
const labelCount = "m-0 inline font-medium wrap-anywhere text-muted";
export function buildDeploymentRows({
  stations,
  looks: { index, look },
  locations,
  columns,
  hiddenGroups,
  setHiddenGroups,
  closed,
  setClosed,
  folded,
  fold,
  query,
  onlyActive,
  draft,
  stageRow,
  initial,
  grouping,
  sort,
  activity,
  stacked,
  current,
  enabled,
  limit,
}: {
  stations: Station[];
  looks: Looks;
  locations: Locations;
  columns: { name: string }[];
  hiddenGroups: string[];
  setHiddenGroups: (groups: string[]) => void;
  closed: string[];
  setClosed: (folders: string[]) => void;
  /** Whether a collection keeps its locations to itself. */
  folded: (group: string) => boolean;
  fold: (group: string) => void;
  query: string;
  onlyActive: boolean;
  draft: Record<string, Row>;
  stageRow: (keys: string[], undo: boolean) => void;
  initial: string;
  grouping: string;
  sort: CollectionSort;
  activity?: Activity;
  stacked: boolean;
  current: RefObject<HTMLTableRowElement | null>;
  enabled: (name: string) => boolean;
  /** How many collections to draw. */
  limit: number;
}) {
  const { shown, multi, tone } = locations;
  const inUse = new Set(
    stations.flatMap((s) => s.data.assignments.map((a) => a.target.harness)),
  );
  // As the sidebar lists them. Machines share one list.
  const catalogs = [...new Set(shown.map((p) => p.station))].map((s) => s.data);
  const every = (read: (data: Station["data"]) => string[] | undefined) => [
    ...new Set(catalogs.flatMap((data) => read(data) ?? [])),
  ];
  const shelf = {
    groups: every((data) => data.catalog.groups),
    pinned: every((data) => data.catalog.pinned),
    order: every((data) => data.catalog.order),
  };
  const memberships = Object.assign({}, ...catalogs.map((d) => d.memberships));
  const groups = sortCollections(
    { catalog: shelf, memberships },
    sort,
    activity,
  );
  const visibleGroups = groups.filter((g) => !hiddenGroups.includes(g));
  const q = query.trim().toLowerCase();
  const used = (g: string) =>
    shown.some((p) =>
      columns.some(({ name: harness }) => {
        const key = rowKey(p.station.machine, {
          group: g,
          project: p.project,
          harness,
        });
        return index.has(key) || !!draft[key];
      }),
    );
  const matching = visibleGroups.filter(
    (g) => g.toLowerCase().includes(q) && (!onlyActive || used(g)),
  );
  // A filter looks inside closed folders. A hidden folder can't be opened.
  const visibleShelf = { ...shelf, groups: visibleGroups };
  const openables = q || onlyActive ? new Set() : openable(visibleShelf);
  const shut = closed.filter(
    (g) => openables.has(g) && visibleGroups.includes(g),
  );
  const listed = matching.filter((g) => inOpenFolder(shelf, g, shut));
  const drawn = listed.slice(0, Math.max(limit, listed.indexOf(initial) + 1));
  const folding = visibleGroups.some((g) => openables.has(g));
  // The folders that a collection shows in, nearest first. A filter leaves
  // some out, and what is in them says so instead.
  const inList = new Set(matching);
  const above = (g: string) => {
    const pin = pinOf(shelf, g);
    if (pin === g) return [];
    const outside = pin ? foldersOf(pin) : [];
    return foldersOf(g).filter((f) => inList.has(f) && !outside.includes(f));
  };
  const indent = (g: string) => above(g).length * 16 + (folding ? 10 : 0);
  // Cells register what selecting them stages, so a drag can reuse it.
  const stageable = new Map<string, Row>();
  // What the cells show, for a legend that explains only that.
  const seen = new Set<Mark>();
  const targets = new Map<
    string,
    { station: Station; target: Target; active: boolean }
  >();
  function cell(p: Place, group: string, harness: string) {
    const { station } = p;
    const { data } = station;
    if (!data.harnesses.some((h) => h.name === harness))
      return (
        <td key={harness} className={unavailable}>
          Unavailable
        </td>
      );
    const found = look(p, group, harness);
    if (found.gone && !found.active)
      return (
        <td key={harness} className={unavailable}>
          <span className="sr-only">Folder missing</span>
        </td>
      );
    const { key, target, active, mark } = found;
    targets.set(key, { station, target, active: !!active });
    seen.add(mark);
    const row = stages(p, found);
    if (row) stageable.set(key, row);
    return (
      <td key={harness} className={gridCell} data-harness={harness}>
        <Cell place={p} look={found} />
      </td>
    );
  }
  /** What a closed collection shows for a harness, in place of its cells. */
  function summary(group: string, harness: string) {
    const all = shown
      .filter(
        ({ station: { data } }) =>
          data.memberships[group] &&
          data.harnesses.some((h) => h.name === harness),
      )
      .map((p) => ({ p, ...look(p, group, harness) }))
      .filter((l) => !l.gone || l.active);
    const mark = loudest.find((m) => all.some((l) => l.mark === m));
    if (!mark)
      return (
        <td key={harness} className={gridCell} data-harness={harness}>
          <span className="sr-only">Off</span>
        </td>
      );
    seen.add(mark);
    // On at Home is on in every project, so count where it works.
    const alike: Mark[] = ["Enabled", "Provided", "There"];
    const same = alike.includes(mark) ? alike : [mark];
    const n = all.filter((l) => same.includes(l.mark)).length;
    const lines = all.map(({ p, mark, via }) => {
      const by = mark === "Partial" ? "Skills provided by " : "Provided by ";
      return `${describe(p)}: ${via ? by + via : marks[mark]}`;
    });
    return (
      <td key={harness} className={gridCell} data-harness={harness}>
        <span
          className="flex h-8 items-center justify-center gap-1.25 text-xs whitespace-nowrap text-muted"
          role="img"
          aria-label={[group, harness, ...lines].join(" · ")}
          title={lines.join("\n")}
        >
          <MarkIcon mark={mark} />
          {n < all.length && `${n} of ${all.length}`}
        </span>
      </td>
    );
  }
  const cells = (p: Place, group: string) =>
    p.station.data.memberships[group] ? (
      columns.map(({ name }) => cell(p, group, name))
    ) : (
      <td colSpan={columns.length} className={unavailable}>
        Not in {inSentence(p.station.machine.alias)}'s library
      </td>
    );

  function catalogFor(group: string) {
    return shown.find((p) => p.station.data.memberships[group])?.station.data
      .catalog;
  }
  function collection(group: string, place?: Place) {
    const members = shown
      .map((p) => p.station.data.memberships[group])
      .find(Boolean);
    const [nearest] = above(group);
    const folder = folderOf(group).slice(nearest ? nearest.length + 1 : 0);
    const inside = shut.includes(group)
      ? matching.filter(
          (g) => g.startsWith(group + "/") && !listed.includes(g) && used(g),
        ).length
      : 0;
    return (
      <div
        className={cn("min-w-0", stacked && "max-w-60")}
        style={{ paddingLeft: indent(group) }}
      >
        <span title={group} className="flex items-center gap-2">
          <CollectionFolder
            name={group}
            catalog={place?.station.data.catalog ?? catalogFor(group)}
            className="size-4 flex-none"
          />
          <span className="max-w-70 overflow-hidden text-ellipsis">
            {leafOf(group)}
          </span>
          {folder && (
            <small className="max-w-60 min-w-0 shrink-99 truncate text-xs font-normal text-muted">
              {folder}
            </small>
          )}
          {members && (
            <small className={labelCount}>{Object.keys(members).length}</small>
          )}
          {inside > 0 && (
            <small className={labelCount}>{inside} deployed inside</small>
          )}
        </span>
      </div>
    );
  }
  /** Opens a folder. `left` is where the label of a top-level row starts. */
  function chevron(group: string, left: number) {
    if (!openables.has(group)) return null;
    const open = !shut.includes(group);
    return (
      <button
        className="absolute inset-y-0 z-1 m-0 w-5 justify-center p-0 text-muted hover:bg-transparent hover:text-ink"
        style={{ left: left + above(group).length * 16 - 12 }}
        aria-label={"Expand or collapse " + group}
        aria-expanded={open}
        onClick={(e) => {
          e.stopPropagation();
          setClosed(toggle(closed, group));
        }}
      >
        <ChevronRight
          className={cn(
            "size-2.5! [transition:rotate_0.15s]",
            open && "rotate-90",
          )}
        />
      </button>
    );
  }
  // A location label names its machine in that machine's colour. In the grid,
  // long paths are cut short, and row labels stack when the table would
  // otherwise scroll sideways. Group rows also count active assignments.
  function place(p: Place, use: "row" | "group" | "list") {
    const { machine, data } = p.station;
    const n = data.assignments.filter(
      (a) => enabled(a.target.harness) && a.target.project === p.project,
    );
    return (
      <div
        className={cn(
          "flex items-center gap-x-3 gap-y-0.5 [&>span]:inline-flex [&>span]:min-w-0 [&>span]:items-center [&>span]:gap-1.5",
          use === "row" && stacked && "flex-col items-start",
          toneClass(tone(machine)),
        )}
      >
        {stations.length > 1 && (
          <span className="font-medium text-(--tone)">
            {machine.alias ? (
              <Server className="size-3.5" />
            ) : (
              <Monitor className="size-3.5" />
            )}
            {label(machine)}
          </span>
        )}
        <span title={p.project ?? data.home}>
          {missing(p) ? (
            <FolderX className="size-3.75 text-warn" aria-label="Missing" />
          ) : p.project ? (
            <FolderCode className="size-3.75 text-muted" />
          ) : (
            <House className="size-3.75 text-muted" />
          )}
          <span
            className={
              use !== "list" ? "max-w-70 overflow-hidden text-ellipsis" : ""
            }
          >
            {where(p)}
          </span>
        </span>
        {use === "group" && (
          <small className={labelCount}>{n.length} deployed</small>
        )}
      </div>
    );
  }

  // The row of the collection opened from the library is marked.
  const mark = (g: string) => g === initial && "bg-pale";
  function deploymentRow(p: Place, group: string, byCollection = false) {
    const content = cells(p, group);
    const keys = columns
      .map(({ name: harness }) =>
        rowKey(p.station.machine, { group, project: p.project, harness }),
      )
      .filter(
        (key) =>
          (stageable.get(key)?.action === "enable" &&
            !stageable.get(key)?.adopt) ||
          draft[key]?.action === "disable",
      );
    const undo =
      keys.length > 0 && keys.every((key) => draft[key]?.action === "enable");
    const action = undo
      ? "Undo for all harnesses"
      : "Deploy to all visible harnesses";
    return (
      <tr
        key={byCollection ? p.key : group}
        className={row}
        data-group={group}
        data-place={multi ? p.key : undefined}
        ref={!multi && group === initial ? current : undefined}
      >
        <th
          scope="row"
          className={cn(gridRowHead, !byCollection && mark(group), "p-0")}
        >
          {!byCollection && chevron(group, multi ? 24 : 14)}
          <button
            className={cn(
              "w-full justify-start rounded-none px-3.5 py-2 text-left font-medium hover:bg-pale hover:text-purple disabled:opacity-100 focus-visible:-outline-offset-2",
              multi && "pl-6 font-normal",
            )}
            style={
              byCollection ? { paddingLeft: 30 + indent(group) } : undefined
            }
            disabled={!keys.length}
            title={
              keys.length ? action : "Already on for every visible harness"
            }
            aria-label={[group, describe(p), action].join(" · ")}
            onClick={() => stageRow(keys, undo)}
          >
            {byCollection ? place(p, "row") : collection(group, p)}
          </button>
        </th>
        {content}
      </tr>
    );
  }
  let body: ReactNode;
  if (!listed.length)
    body = (
      <tbody>
        <tr>
          <td colSpan={columns.length + 1} className={unavailable}>
            {!groups.length ? (
              "Create a collection in the library, or connect a machine that has collections."
            ) : visibleGroups.length ? (
              "No collections match."
            ) : (
              <>
                All collections here are hidden.{" "}
                <button
                  className="w-auto min-h-0 gap-1.25 border-0 bg-transparent p-0 [font-size:inherit] whitespace-nowrap text-purple hover:underline"
                  onClick={() => setHiddenGroups([])}
                >
                  Show all collections
                </button>
              </>
            )}
          </td>
        </tr>
      </tbody>
    );
  else if (!multi)
    body = <tbody>{drawn.map((g) => deploymentRow(shown[0], g))}</tbody>;
  else if (grouping === "collection")
    body = drawn.map((g) => (
      <tbody key={g}>
        <tr
          className={cn(row, collectionRow)}
          data-group={g}
          ref={g === initial ? current : undefined}
          onClick={() => fold(g)}
        >
          <th scope="rowgroup" className={cn(gridRowHead, mark(g), "p-0")}>
            {chevron(g, 14)}
            <button
              className="min-h-10 w-full justify-between gap-3 rounded-none px-3.5 py-0 text-left hover:bg-transparent focus-visible:-outline-offset-2"
              aria-expanded={!folded(g)}
              title={folded(g) ? "Show its locations" : "Hide its locations"}
            >
              {collection(g)}
              <ChevronDown
                className={cn(
                  "size-3.5! text-muted [transition:rotate_0.15s]",
                  !folded(g) && "rotate-180",
                )}
              />
            </button>
          </th>
          {folded(g) ? (
            columns.map(({ name }) => summary(g, name))
          ) : (
            <td colSpan={columns.length} className={gridCell} />
          )}
        </tr>
        {!folded(g) && shown.map((p) => deploymentRow(p, g, true))}
      </tbody>
    ));
  else
    body = shown.map((p) => (
      <tbody key={p.key}>
        <tr className={row} data-place={p.key}>
          <th
            scope="rowgroup"
            colSpan={columns.length + 1}
            className={groupHead}
          >
            {place(p, "group")}
          </th>
        </tr>
        {drawn.map((g) => deploymentRow(p, g))}
      </tbody>
    ));

  return {
    index,
    seen,
    inUse,
    groups,
    visibleGroups,
    q,
    listed,
    drawn,
    stageable,
    targets,
    catalogFor,
    place,
    body,
  };
}
export type DeploymentRows = ReturnType<typeof buildDeploymentRows>;
/** What a closed collection shows first when its locations differ. */
const loudest: Mark[] = [
  "Staged",
  "Changed",
  "Enabled",
  "Provided",
  "There",
  "Partial",
];
