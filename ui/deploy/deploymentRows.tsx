import {
  Check,
  ChevronDown,
  ChevronRight,
  CornerDownRight,
  FolderCode,
  FolderX,
  House,
  Monitor,
  Plus,
  RefreshCw,
  Server,
} from "lucide-react";
import type { RefObject } from "react";
import { type ReactNode } from "react";
import { CollectionFolder } from "../components/CollectionFolder";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import { cn } from "../components/ui";
import {
  depthOf,
  foldersOf,
  inOpenFolder,
  leafOf,
  openable,
  sortCollections,
  type CollectionSort,
} from "../lib/collections";
import { inSentence, type Machine } from "../lib/hosts";
import type { Activity } from "../library/activity";
import {
  assignmentSkills,
  toggle,
  type Assignment,
  type Resource,
  type Target,
} from "../lib/types";
import {
  describe,
  where,
  type Locations,
  missing,
  type Place,
} from "./DeploymentLocations";
import { adoptable } from "./destinations";
import { staging } from "./StagedChanges";
import { label, rowKey, type Row, type Station } from "./stations";
import { gridRowHead, groupHead, tone as toneClass } from "./styles";
import { membership, pending as pendingFor } from "./updates";

// Resources by ID, built once per scan.
const itemCache = new WeakMap<Station["data"], Map<string, Resource>>();
function itemsOf(data: Station["data"]) {
  let items = itemCache.get(data);
  if (!items) {
    items = new Map(data.inventory.items.map((r) => [r.id, r]));
    itemCache.set(data, items);
  }
  return items;
}

type Members = { ids: string[]; some: boolean; every: boolean };

// Grid cells. A cell is on, changed, off or staged; a cell another location
// already provides shows where it comes from.
const gridCell = "border-b border-hairline bg-surface p-1 text-left";
const unavailable =
  "border-b border-hairline bg-transparent bg-[image:repeating-linear-gradient(135deg,transparent_0_8px,color-mix(in_srgb,var(--line)_60%,transparent)_8px_9px)] p-1 text-left text-muted italic";
const cellButton =
  "group relative h-8 min-h-8 w-full gap-1.25 border border-transparent px-2 py-0 text-xs whitespace-nowrap [scroll-margin-block:56px_96px] [&_svg]:size-3.5";
const cellStates: Record<string, string> = {
  Off: "bg-transparent text-muted hover:bg-bg focus-visible:bg-bg",
  Enabled: "bg-transparent hover:bg-bg",
  Changed: "bg-transparent hover:bg-bg",
};
// Each cell is a socket on a patch bay: hollow when off, lit when the
// collection is wired to that harness, amber when an update is waiting.
const socket =
  "inline-grid size-4.5 flex-none place-items-center rounded-full [&>svg]:size-2.75! [&>svg]:stroke-[3]";
const sockets: Record<string, string> = {
  Off: "border border-[color-mix(in_srgb,var(--line),var(--muted)_45%)] text-muted [&>svg]:opacity-0 group-hover:[&>svg]:opacity-100 group-focus-visible:[&>svg]:opacity-100 group-hover:border-purple group-hover:text-purple",
  Enabled: "bg-accent text-white",
  Changed: "bg-warn text-surface",
  // Off, with its skills already provided: half lit.
  Partial:
    "border border-[color-mix(in_srgb,var(--line),var(--muted)_45%)] bg-[linear-gradient(90deg,color-mix(in_srgb,var(--muted)_45%,transparent)_50%,transparent_50%)] text-muted [&>svg]:opacity-0 group-hover:[&>svg]:opacity-100 group-focus-visible:[&>svg]:opacity-100 group-hover:border-purple group-hover:bg-none group-hover:text-purple",
};
function Socket({ state }: { state: keyof typeof sockets }) {
  return (
    <span className={cn(socket, sockets[state])}>
      {state === "Enabled" ? (
        <Check />
      ) : state === "Changed" ? (
        <RefreshCw />
      ) : (
        <Plus />
      )}
    </span>
  );
}
const names = { Off: "Off", Enabled: "On", Changed: "Update available" };
const stagedOn =
  "border-[1.5px] border-dashed border-purple bg-pale text-purple";
const stagedOff =
  "border-[1.5px] border-dashed border-danger bg-removed-bg text-danger";
const viaCell =
  "relative box-border flex h-8 w-0 min-w-full items-center justify-center gap-1.25 rounded-md px-1.5 text-xs whitespace-nowrap text-muted [scroll-margin-block:56px_96px] [&_span]:min-w-0 [&_span]:overflow-hidden [&_span]:text-ellipsis [&_svg]:size-3.25";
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
  const index = new Map<string, Assignment>();
  for (const s of stations)
    for (const a of s.data.assignments)
      index.set(rowKey(s.machine, a.target), a);
  const on = (m: Machine, target: Target) => {
    const key = rowKey(m, target);
    const staged = draft[key]?.action;
    return staged === "enable" || (index.has(key) && staged !== "disable");
  };
  const members = new Map<string, Members>();
  function membersOf(data: Station["data"], group: string) {
    const key = stations.findIndex((s) => s.data === data) + "\n" + group;
    let found = members.get(key);
    if (!found) {
      const items = itemsOf(data);
      const ids = Object.keys(data.memberships[group] ?? {});
      const skills = ids.filter((id) => items.get(id)?.kind === "Skill");
      found = {
        ids,
        some: skills.length > 0,
        every: skills.length === ids.length,
      };
      members.set(key, found);
    }
    return found;
  }
  // What deployments put where a harness reads it.
  const placed = new Map<string, Set<string>>();
  function placedFor(data: Station["data"], harness: string) {
    const key = stations.findIndex((s) => s.data === data) + "\n" + harness;
    let found = placed.get(key);
    if (!found) {
      const { home = [], project = [] } = data.skillSources?.[harness] ?? {};
      const folders = [harness, ...home, ...project];
      found = new Set(
        data.assignments
          .filter((a) => folders.includes(a.target.harness))
          .flatMap((a) => [...assignmentSkills(a).current]),
      );
      placed.set(key, found);
    }
    return found;
  }
  // A harness reads Home in every project, and a collection includes its
  // nested collections, so either can already provide a cell.
  // Where the cell's collection already reaches this harness. `partial`
  // means only its skills do, so the cell can still be turned on for the rest.
  function coveredBy(
    p: Place,
    group: string,
    harness: string,
  ): { via: string[]; harnesses?: boolean; partial?: boolean } {
    const m = p.station.machine;
    const parent = foldersOf(group).find((g) =>
      on(m, { group: g, project: p.project, harness }),
    );
    if (parent) return { via: [parent.split("/").at(-1)!] };
    const lineage = [group, ...foldersOf(group)];
    if (
      p.project !== null &&
      lineage.some((g) => on(m, { group: g, project: null, harness }))
    )
      return { via: ["Home"] };
    // Another harness's skill folder that this one reads, such as Claude
    // Code's .claude/skills, covers only skills. Account for isolation
    // before a staged deployment writes Grok's import settings.
    const { data } = p.station;
    if (
      data.compat?.some(
        (s) =>
          s.harness === harness &&
          s.on &&
          (harness === "Grok" || !s.folders.length),
      )
    )
      return { via: [] };
    const skills = membersOf(data, group);
    if (!skills.some) return { via: [] };
    const partial = !skills.every;
    const sources = data.skillSources?.[harness];
    const at = (project: string | null, names: string[] = []) =>
      names.filter((name) =>
        lineage.some((g) => on(m, { group: g, project, harness: name })),
      );
    const via = [
      ...new Set([
        ...(p.project !== null ? at(p.project, sources?.project) : []),
        ...at(null, sources?.home),
      ]),
    ];
    return { via, harnesses: true, partial };
  }

  // The harness already reads every resource from where it is, such as skills
  // in its own folder, so a deployment would have nothing to install.
  function inPlace({ station: { data }, project }: Place, target: Target) {
    const { ids } = membersOf(data, target.group);
    const items = itemsOf(data);
    const skips = data.compat?.some(
      (s) => s.harness === target.harness && s.on,
    );
    // Readers a deployment adds don't count. Removing it takes them away.
    const deployed = placedFor(data, target.harness);
    return (
      ids.length > 0 &&
      ids.every((id) => {
        const item = items.get(id);
        const readers = [
          ...(item?.locations?.Home ?? []),
          ...(project ? (item?.locations?.[project] ?? []) : []),
        ];
        return (
          readers.includes(target.harness) &&
          !deployed.has(id) &&
          (!skips ||
            readers[0] === target.harness ||
            // Isolation leaves the shared folder alone.
            item!.path.includes("/.agents/skills/"))
        );
      })
    );
  }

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
  const indent = (g: string) => depthOf(shelf, g) * 16 + (folding ? 10 : 0);
  // Cells register what selecting them stages, so a drag can reuse it.
  const stageable = new Map<string, Row>();
  // What the cells show, for a legend that explains only that.
  const seen = new Set<Mark>();
  const targets = new Map<
    string,
    { station: Station; target: Target; active: boolean }
  >();
  function look(p: Place, group: string, harness: string) {
    const { machine, data } = p.station;
    const target = { group, project: p.project, harness };
    const key = rowKey(machine, target);
    const active = index.get(key);
    const gone = missing(p);
    const pending = active && !gone && pendingFor(data.memberships, active);
    const staged = draft[key]?.action;
    const covered =
      !active && !staged ? coveredBy(p, group, harness) : { via: [] };
    const via = covered.via.join(" and ");
    const there =
      !active && !staged && (!via || covered.partial) && inPlace(p, target);
    const mark: Mark = staged
      ? "Staged"
      : pending
        ? "Changed"
        : active
          ? "Enabled"
          : via && !covered.partial
            ? "Provided"
            : there
              ? "There"
              : via
                ? "Partial"
                : "Off";
    return { target, key, active, gone, pending, staged, covered, via, mark };
  }
  function cell(p: Place, group: string, harness: string) {
    const { station } = p;
    const { data } = station;
    if (!data.harnesses.some((h) => h.name === harness))
      return (
        <td key={harness} className={unavailable}>
          Unavailable
        </td>
      );
    const { target, key, active, gone, pending, staged, covered, via, mark } =
      look(p, group, harness);
    if (gone && !active)
      return (
        <td key={harness} className={unavailable}>
          <span className="sr-only">Folder missing</span>
        </td>
      );
    const state = pending ? "Changed" : active ? "Enabled" : "Off";
    const name = [group, describe(p), harness];
    // Cursor can't be told to skip Claude Code's or Codex's folder.
    const fixed =
      harness === "Cursor" &&
      covered.via.some((n) => n === "Claude Code" || n === "Codex")
        ? " Cursor reads their skills, and RigRune can't turn that off."
        : "";
    // Harnesses show as logos, which keeps the column narrow.
    const source = covered.harnesses ? (
      <span className="inline-flex items-center gap-0.5">
        {covered.via.map((n) => (
          <HarnessLogo key={n} name={n} className="size-3.5" />
        ))}
      </span>
    ) : (
      <span>{via}</span>
    );
    targets.set(key, { station, target, active: !!active });
    seen.add(mark);
    if (mark === "Provided")
      return (
        <td key={harness} className={gridCell} data-harness={harness}>
          <span
            className={viaCell}
            role="img"
            data-key={key}
            aria-label={[...name, "Provided by " + via].join(" · ")}
            title={"Provided by " + via + "." + (fixed || " Change it there.")}
          >
            <CornerDownRight />
            {source}
          </span>
        </td>
      );
    if (mark === "There") {
      // Nothing to install, but RigRune can take over what is in the
      // harness's own folder and settings.
      const manage = adoptable(data, target, []);
      const Cell = manage ? "button" : "span";
      if (manage)
        stageable.set(key, {
          station,
          target,
          action: "enable",
          adopt: true,
          exclude: [],
        });
      return (
        <td key={harness} className={gridCell} data-harness={harness}>
          <Cell
            className={cn(viaCell, manage && "bg-transparent hover:bg-bg")}
            role={manage ? undefined : "img"}
            data-key={key}
            aria-label={[...name, "Already there"].join(" · ")}
            title={
              `${harness} already reads everything in ${group} from where it is. ` +
              (manage
                ? "Select to manage it with this collection"
                : "There is nothing to deploy")
            }
          >
            <Check />
          </Cell>
        </td>
      );
    }
    stageable.set(key, {
      station,
      target,
      action: active ? (pending ? "refresh" : "disable") : "enable",
      adopt: false,
      exclude: membership(data.memberships, group, active).excluded,
    });
    const status = staged ? staging[staged] : names[state];
    return (
      <td key={harness} className={gridCell} data-harness={harness}>
        <button
          className={cn(
            cellButton,
            staged
              ? staged === "disable"
                ? stagedOff
                : stagedOn
              : cellStates[state],
          )}
          data-key={key}
          aria-pressed={!!staged}
          aria-label={[
            ...name,
            status,
            ...(via ? ["Skills provided by " + via] : []),
          ].join(" · ")}
          title={
            staged
              ? "Staged. Select again to undo"
              : active
                ? pending
                  ? `Update available: ${pending}. Select to update`
                  : gone
                    ? "The project folder is no longer there. Select to remove"
                    : "On. Select to remove"
                : via
                  ? "Its skills are provided by " +
                    via +
                    ". Select to deploy the rest." +
                    fixed
                  : "Off. Select to deploy"
          }
        >
          {staged === "enable" && (
            <>
              <Plus />
              On
            </>
          )}
          {staged === "disable" && <s>Off</s>}
          {staged === "refresh" && (
            <>
              <RefreshCw />
              Update
            </>
          )}
          {!staged && (
            <Socket state={via && state === "Off" ? "Partial" : state} />
          )}
          {via && (
            <span className="inline-flex items-center gap-0.5 [&>svg]:size-3.25!">
              <CornerDownRight />
              {source}
            </span>
          )}
        </button>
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
        style={{ left: left + depthOf(shelf, group) * 16 - 12 }}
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
const marks = {
  Enabled: "On",
  Changed: "Update available",
  Off: "Off",
  Partial: "Off, but its skills are already provided",
  Provided: "Provided by Home, a parent or another harness",
  There: "Already there",
  Staged: "Staged",
};
type Mark = keyof typeof marks;
/** What a closed collection shows first when its locations differ. */
const loudest: Mark[] = [
  "Staged",
  "Changed",
  "Enabled",
  "Provided",
  "There",
  "Partial",
];
function MarkIcon({ mark }: { mark: Mark }) {
  if (mark === "Provided") return <CornerDownRight className="size-3.5" />;
  if (mark === "There") return <Check className="size-3.5" />;
  if (mark === "Staged")
    return <i className={cn("h-3.5 w-5 rounded-sm", stagedOn)} />;
  return <Socket state={mark} />;
}
export function GridLegend({ seen }: { seen: Set<Mark> }) {
  return (
    <div
      className="mx-0.5 mt-2.5 mb-0 flex flex-wrap gap-x-4.5 gap-y-1.5 text-xs text-muted [&>span]:inline-flex [&>span]:items-center [&>span]:gap-1.75"
      aria-hidden="true"
    >
      {(Object.keys(marks) as Mark[])
        .filter((mark) => seen.has(mark))
        .map((mark) => (
          <span key={mark}>
            <MarkIcon mark={mark} />
            {marks[mark]}
          </span>
        ))}
    </div>
  );
}
