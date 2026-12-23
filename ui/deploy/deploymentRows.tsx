import {
  Check,
  CornerDownRight,
  FolderCode,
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
import { type Machine } from "../lib/hosts";
import {
  assignmentSkills,
  type Assignment,
  type Resource,
  type Target,
} from "../lib/types";
import {
  describe,
  where,
  type Locations,
  type Place,
} from "./DeploymentLocations";
import { adoptable } from "./destinations";
import { staging } from "./StagedChanges";
import { label, rowKey, type Row, type Station } from "./stations";
import { rowHead, tone as toneClass } from "./styles";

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

// Nearest parent first: "A/B/C" gives "A/B", then "A".
const parents = (group: string) =>
  group
    .split("/")
    .slice(1)
    .map((_, i) =>
      group
        .split("/")
        .slice(0, i + 1)
        .join("/"),
    )
    .reverse();

// Grid cells. A cell is on, changed, off or staged; a cell another location
// already provides shows where it comes from.
const gridCell = "border-b border-line bg-surface p-1 text-left";
const unavailable =
  "border-b border-line bg-transparent bg-[image:repeating-linear-gradient(135deg,transparent_0_8px,color-mix(in_srgb,var(--line)_60%,transparent)_8px_9px)] p-1 text-left text-muted italic";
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
  Off: "border-[1.5px] border-[color-mix(in_srgb,var(--line),var(--muted)_28%)] text-muted [&>svg]:opacity-0 group-hover:[&>svg]:opacity-100 group-focus-visible:[&>svg]:opacity-100 group-hover:border-purple group-hover:text-purple",
  Enabled:
    "bg-accent text-white shadow-[0_0_0_3px_color-mix(in_srgb,var(--accent)_20%,transparent)]",
  Changed:
    "bg-warn text-surface shadow-[0_0_0_3px_color-mix(in_srgb,var(--warn)_22%,transparent)]",
  // Off, with its skills already provided: half lit.
  Partial:
    "border-[1.5px] border-[color-mix(in_srgb,var(--line),var(--muted)_28%)] bg-[linear-gradient(90deg,color-mix(in_srgb,var(--muted)_45%,transparent)_50%,transparent_50%)] text-muted [&>svg]:opacity-0 group-hover:[&>svg]:opacity-100 group-focus-visible:[&>svg]:opacity-100 group-hover:border-purple group-hover:bg-none group-hover:text-purple",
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
  "relative box-border flex h-8 w-0 min-w-full items-center justify-center gap-1.25 rounded-md border border-dashed border-line px-1.5 text-xs whitespace-nowrap text-muted [scroll-margin-block:56px_96px] [&_span]:min-w-0 [&_span]:overflow-hidden [&_span]:text-ellipsis [&_svg]:size-3.25";
const legendKey =
  "relative inline-flex h-5 w-7.5 items-center justify-center rounded-sm border border-transparent p-0 [&_svg]:size-3";
// Rows keep clear of the sticky header and the staged-changes tray when
// scrolled into view.
const row = "[scroll-margin-block:56px_96px]";
// The first column is as wide as its labels need.
const gridRowHead = cn(
  rowHead,
  "z-1 max-w-none min-w-0 py-2 whitespace-nowrap",
);
const groupHead = cn(
  gridRowHead,
  "static bg-bg [tbody+tbody_&]:border-t [&>div]:sticky [&>div]:left-3.5 [&>div]:w-max",
);
const labelCount = "m-0 inline font-medium wrap-anywhere text-muted";
export function buildDeploymentRows({
  stations,
  locations,
  columns,
  hiddenGroups,
  setHiddenGroups,
  query,
  onlyActive,
  draft,
  stageRow,
  initial,
  grouping,
  stacked,
  current,
  enabled,
}: {
  stations: Station[];
  locations: Locations;
  columns: { name: string }[];
  hiddenGroups: string[];
  setHiddenGroups: (groups: string[]) => void;
  query: string;
  onlyActive: boolean;
  draft: Record<string, Row>;
  stageRow: (keys: string[], undo: boolean) => void;
  initial: string;
  grouping: string;
  stacked: boolean;
  current: RefObject<HTMLTableRowElement | null>;
  enabled: (name: string) => boolean;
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
    const parent = parents(group).find((g) =>
      on(m, { group: g, project: p.project, harness }),
    );
    if (parent) return { via: [parent.split("/").at(-1)!] };
    const lineage = [group, ...parents(group)];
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
    const members = Object.keys(data.memberships[group] ?? {});
    const items = itemsOf(data);
    const isSkill = (id: string) => items.get(id)?.kind === "Skill";
    if (!members.some(isSkill)) return { via: [] };
    const partial = !members.every(isSkill);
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
    const ids = Object.keys(data.memberships[target.group] ?? {});
    const items = itemsOf(data);
    const skips = data.compat?.some(
      (s) => s.harness === target.harness && s.on,
    );
    // Readers a deployment adds don't count. Removing it takes them away.
    const { home = [], project: local = [] } =
      data.skillSources?.[target.harness] ?? {};
    const folders = [target.harness, ...home, ...local];
    const deployed = new Set(
      data.assignments
        .filter((a) => folders.includes(a.target.harness))
        .flatMap((a) => [...assignmentSkills(a).current]),
    );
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
          (!skips || readers[0] === target.harness)
        );
      })
    );
  }

  const inUse = new Set(
    stations.flatMap((s) => s.data.assignments.map((a) => a.target.harness)),
  );
  const groups = [
    ...new Set(shown.flatMap((p) => p.station.data.catalog.groups)),
  ].sort();
  const visibleGroups = groups.filter((g) => !hiddenGroups.includes(g));
  const q = query.trim().toLowerCase();
  const listed = visibleGroups.filter(
    (g) =>
      g.toLowerCase().includes(q) &&
      (!onlyActive ||
        shown.some((p) =>
          columns.some(({ name: harness }) => {
            const key = rowKey(p.station.machine, {
              group: g,
              project: p.project,
              harness,
            });
            return index.has(key) || !!draft[key];
          }),
        )),
  );
  // Cells register what selecting them stages, so a drag can reuse it.
  const stageable = new Map<string, Row>();
  const targets = new Map<
    string,
    { station: Station; target: Target; active: boolean }
  >();
  function cell(p: Place, group: string, harness: string) {
    const { station, project } = p;
    const { machine, data } = station;
    if (!data.harnesses.some((h) => h.name === harness))
      return (
        <td key={harness} className={unavailable}>
          Unavailable
        </td>
      );
    const members = data.memberships[group];
    const target = { group, project, harness };
    const key = rowKey(machine, target);
    const active = index.get(key);
    const { current: claim, duplicates } = assignmentSkills(active);
    const excluded =
      active?.excluded ??
      (active ? Object.keys(members).filter((id) => !claim.has(id)) : []);
    const expected = Object.keys(members).filter(
      (id) => !excluded.includes(id),
    );
    const pending =
      active &&
      (active.copyUpdates?.length ||
        active.changed?.length ||
        active.moved?.length ||
        duplicates.length ||
        expected.length !== claim.size ||
        expected.some((id) => !claim.has(id)));
    const staged = draft[key]?.action;
    const state = pending ? "Changed" : active ? "Enabled" : "Off";
    const name = [group, describe(p), harness];
    const covered =
      !active && !staged ? coveredBy(p, group, harness) : { via: [] };
    const { partial } = covered;
    const via = covered.via.join(" and ");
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
    if (via && !partial)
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
    if (!active && !staged && inPlace(p, target)) {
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
      exclude: excluded,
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
                  ? active.changed?.length
                    ? "Something deployed here was edited or deleted. Select to update"
                    : "Update available. Select to update"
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
  const cells = (p: Place, group: string) =>
    p.station.data.memberships[group] ? (
      columns.map(({ name }) => cell(p, group, name))
    ) : (
      <td colSpan={columns.length} className={unavailable}>
        Not in {label(p.station.machine)}'s library
      </td>
    );

  function catalogFor(group: string) {
    return shown.find((p) => p.station.data.memberships[group])?.station.data
      .catalog;
  }
  function collection(group: string, place?: Place) {
    const parts = group.split("/");
    const members = shown
      .map((p) => p.station.data.memberships[group])
      .find(Boolean);
    return (
      <div
        className="flex flex-col items-start gap-0.5"
        style={{ paddingLeft: (parts.length - 1) * 16 }}
      >
        <span title={group} className="flex items-center gap-2">
          <CollectionFolder
            name={group}
            catalog={place?.station.data.catalog ?? catalogFor(group)}
            className="size-4"
          />
          <b className="max-w-70 overflow-hidden text-ellipsis">
            {parts.at(-1)}
          </b>
          {members && (
            <small className={labelCount}>{Object.keys(members).length}</small>
          )}
        </span>
      </div>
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
          <span className="text-[12.5px] font-semibold text-(--tone)">
            {machine.alias ? (
              <Server className="size-3.5" />
            ) : (
              <Monitor className="size-3.5" />
            )}
            {label(machine)}
          </span>
        )}
        <span title={p.project ?? data.home}>
          {p.project ? (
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
  const mark = (g: string) =>
    g === initial && "shadow-[inset_3px_0_var(--purple)]";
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
          <button
            className="w-full justify-start rounded-none px-3.5 py-2 text-left font-semibold hover:bg-pale hover:text-purple disabled:opacity-100"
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
    body = <tbody>{listed.map((g) => deploymentRow(shown[0], g))}</tbody>;
  else if (grouping === "collection")
    body = listed.map((g) => (
      <tbody key={g}>
        <tr
          className={row}
          data-group={g}
          ref={g === initial ? current : undefined}
        >
          <th
            scope="rowgroup"
            colSpan={columns.length + 1}
            className={cn(groupHead, mark(g))}
          >
            {collection(g)}
          </th>
        </tr>
        {shown.map((p) => deploymentRow(p, g, true))}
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
        {listed.map((g) => deploymentRow(p, g))}
      </tbody>
    ));

  return {
    index,
    inUse,
    groups,
    visibleGroups,
    q,
    listed,
    stageable,
    targets,
    catalogFor,
    place,
    body,
  };
}
export type DeploymentRows = ReturnType<typeof buildDeploymentRows>;
export function GridLegend() {
  return (
    <div
      className="mx-0.5 mt-2.5 mb-0 flex flex-wrap gap-x-4.5 gap-y-1.5 text-xs text-muted [&>span]:inline-flex [&>span]:items-center [&>span]:gap-1.75"
      aria-hidden="true"
    >
      <span>
        <Socket state="Enabled" />
        On
      </span>
      <span>
        <Socket state="Changed" />
        Update available
      </span>
      <span>
        <Socket state="Off" />
        Off
      </span>
      <span>
        <i
          className={cn(
            legendKey,
            "gap-1.25 border-dashed border-line text-xs whitespace-nowrap text-muted",
          )}
        >
          <CornerDownRight />
        </i>
        Provided by Home, a parent or another harness
      </span>
      <span>
        <i
          className={cn(
            legendKey,
            "border-dashed border-line text-xs text-muted",
          )}
        >
          <Check />
        </i>
        Already there
      </span>
      <span>
        <Socket state="Partial" />
        Off · skills provided
      </span>
      <span>
        <i className={cn(legendKey, stagedOn)}>
          <Plus />
        </i>
        Staged
      </span>
    </div>
  );
}
