import { SelectField } from "../components/FilterMenu";
import { CollectionFolder } from "../components/CollectionFolder";
import { MemberIcon } from "../components/resources/ResourceIcon";
import { useHarnesses, usePreferences } from "../settings/preferences";
import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type MouseEvent,
  type ReactNode,
} from "react";
import { call, type Machine } from "../lib/hosts";
import { short } from "../app/navigation";
import { toggle, type Assignment, type Plan, type Target } from "../lib/types";
import {
  hostKey,
  label,
  machineChoices,
  rowKey,
  type Station,
  type Row,
} from "./stations";
import { DeploymentReview, type Review } from "./DeploymentReview";
import {
  Check,
  Columns3,
  CornerDownRight,
  Eye,
  EyeOff,
  FolderCode,
  House,
  MapPinOff,
  Monitor,
  Plus,
  RefreshCw,
  Rows3,
  Search,
  Server,
  Settings2,
} from "lucide-react";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import {
  anchorOf,
  ContextMenu,
  type MenuAnchor,
  type MenuItem,
} from "../components/ContextMenu";
import { AssignmentRow } from "./Activation";
import { ViewToggle } from "../components/ViewToggle";
import { isStrings, useStored } from "../lib/stored";
import { ScrollTable } from "../components/ScrollTable";
import {
  adopt as adoptLabel,
  alert,
  change,
  cn,
  member,
  memberSummary,
  members as memberList,
  outline,
  placeholder,
  primary,
  seg,
  segButton,
} from "../components/ui";
import {
  addMachine,
  card,
  connect as connectButton,
  firstHeadCell,
  headCell,
  matrix,
  rowHead,
  tone as toneClass,
} from "./styles";

const staging = { enable: "Enable", disable: "Disable", refresh: "Update" };
// The header row's menu chooses harness columns, the first column's menu
// chooses collection rows, and a cell's menu acts on that cell.
type Menu = MenuAnchor & {
  kind: "harness" | "collection" | "cell";
  harness?: string;
  key?: string;
  group?: string;
  place?: string;
};

// A place is one machine's Home or one of its projects.
type Place = { station: Station; project: string | null; key: string };
const placeKey = (m: Machine, project: string | null) =>
  JSON.stringify([hostKey(m), project]);
const where = (p: Place) =>
  p.project ? short(p.project, p.station.data.home) : "Home";
const describe = (p: Place) => label(p.station.machine) + " · " + where(p);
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

export function MachineChip({
  machine,
  tone,
}: {
  machine: Machine;
  tone: number;
}) {
  return (
    <span
      className={cn(
        "inline-flex h-6.5 flex-none items-center gap-1.5 rounded-md bg-(--tone) px-2.25 text-[12.5px] font-[650] whitespace-nowrap text-white dark:text-[#191a28] [&_svg]:size-3.5",
        toneClass(tone),
      )}
    >
      {machine.alias ? <Server /> : <Monitor />}
      {label(machine)}
    </span>
  );
}

// Grid cells. A cell is on, changed, off or staged; a cell another location
// already provides shows where it comes from.
const gridCell = "border-b border-line bg-surface p-1 text-left";
const unavailable =
  "border-b border-line bg-transparent bg-[image:repeating-linear-gradient(135deg,transparent_0_8px,color-mix(in_srgb,var(--line)_60%,transparent)_8px_9px)] p-1 text-left text-muted italic";
const cellButton =
  "relative h-8 min-h-8 w-full gap-1.25 border border-transparent px-2 py-0 text-xs whitespace-nowrap [scroll-margin-block:56px_96px] [&_svg]:size-3.5";
const cellStates: Record<string, string> = {
  Off: "bg-transparent text-muted hover:border-line hover:bg-bg focus-visible:border-line focus-visible:bg-bg hover:after:content-['+'] focus-visible:after:content-['+'] after:text-[16px] after:font-normal",
  Enabled: "bg-mint text-green hover:border-current",
  Changed: "bg-warn-bg text-warn hover:border-current",
};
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
const columnsButton = cn(
  outline,
  "flex-none gap-1.5 text-sm [&_small]:text-[11.5px] [&_small]:text-muted [&_small]:tabular-nums [&_svg]:w-3.75 [&_svg]:text-muted",
);

type Props = {
  manageHarnesses: () => void;
  stations: Station[];
  all: Machine[];
  initial: string;
  onAddMachine: () => void;
  connect: (m: Machine) => void;
  open: (station: Station, target: Target) => void;
  setBusy: (v: boolean) => void;
  changed: (s: Station) => void;
};
export function DeploymentGrid({
  stations,
  all,
  initial,
  manageHarnesses,
  onAddMachine,
  connect,
  open,
  setBusy,
  changed,
}: Props) {
  const [draft, setDraft] = useState<Record<string, Row>>({});
  const [plans, setPlans] = useState<Review[]>();
  const [error, setError] = useState("");
  const {
    ordered: harnesses,
    visible: columns,
    hidden,
    enabled,
    compare,
  } = useHarnesses(stations[0].data.harnesses);
  const [hiddenGroups, setHiddenGroups] = useStored(
    "deploy:hidden-collections",
    [],
    isStrings,
  );
  const [chosen, setChosen] = useStored("deploy:where", [], isStrings);
  const {
    hiddenHarnesses: [, setHidden],
    grouping: [grouping, setGrouping],
    deployView: [view, setView],
  } = usePreferences();
  const [query, setQuery] = useState("");
  const [onlyActive, setOnlyActive] = useState(false);
  const [details, setDetails] = useState(false);
  const [menu, setMenu] = useState<Menu>();
  const [stacked, setStacked] = useState(false);
  const paint = useRef<"stage" | "unstage">(undefined);
  const current = useRef<HTMLTableRowElement>(null);
  const scroller = useRef<HTMLDivElement>(null);
  const oneLine = useRef(0);
  const rows = Object.values(draft);
  useEffect(() => {
    if (!rows.some((r) => !enabled(r.target.harness))) return;
    setDraft(
      Object.fromEntries(
        Object.entries(draft).filter(([, r]) => enabled(r.target.harness)),
      ),
    );
    setPlans(undefined);
    setError(
      "Staged changes for hidden harnesses were cleared. Review the remaining destinations.",
    );
  }, [enabled]);
  useEffect(() => {
    if (
      !plans &&
      rows.some(
        (r) =>
          !stations.some(
            (s) =>
              s.machine.alias === r.station.machine.alias &&
              s.data.version === r.station.data.version,
          ),
      )
    ) {
      setDraft({});
      setError("The library changed. Choose the destinations again.");
    }
  }, [stations, plans]);
  useEffect(() => {
    const stop = () => (paint.current = undefined);
    addEventListener("pointerup", stop);
    addEventListener("blur", stop);
    return () => {
      removeEventListener("pointerup", stop);
      removeEventListener("blur", stop);
    };
  }, []);
  useEffect(() => {
    current.current?.scrollIntoView({ block: "nearest" });
  }, []);
  // Location labels sit on one line while the table fits. When it would
  // scroll sideways, the location moves under the machine name to keep the
  // first column narrow, until there is room for one line again.
  const shape = useRef("");
  const shapeNow = useRef("");
  const fitLabels = useRef(() => {});
  fitLabels.current = () => {
    const el = scroller.current;
    if (!el) return;
    if (shape.current !== shapeNow.current) {
      shape.current = shapeNow.current;
      if (stacked) return setStacked(false);
    }
    if (!stacked && el.scrollWidth > el.clientWidth + 1) {
      oneLine.current = el.scrollWidth;
      setStacked(true);
    } else if (stacked && el.clientWidth >= oneLine.current) setStacked(false);
  };
  useLayoutEffect(() => {
    fitLabels.current();
  });
  useEffect(() => {
    const el = scroller.current;
    if (!el) return;
    const watch = new ResizeObserver(() => fitLabels.current());
    watch.observe(el);
    return () => watch.disconnect();
  }, [view, !!plans]);
  async function preview() {
    setBusy(true);
    setError("");
    try {
      const reviewed = await Promise.all(
        machineChoices(stations, rows).map(async ({ station, choices }) => {
          const payload = {
            action: "batch" as const,
            version: station.data.version,
            rows: choices,
          };
          try {
            const plan = await call<Plan>(station.machine, payload);
            return { station, payload, plan };
          } catch (e) {
            return {
              station,
              payload,
              plan: {
                review: "failed:" + station.machine.alias,
                changes: [],
                blocked: [String(e)],
              },
            };
          }
        }),
      );
      if (!reviewed.length)
        throw new Error(
          "Machine list changed. Choose your destinations again.",
        );
      setPlans(reviewed);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }
  if (plans)
    return (
      <DeploymentReview
        plans={plans}
        changed={changed}
        setBusy={setBusy}
        back={() => {
          setPlans(undefined);
          if (plans.some((p) => !stations.includes(p.station))) setDraft({});
        }}
      />
    );

  const tone = (m: Machine) =>
    Math.max(
      0,
      all.findIndex((x) => hostKey(x) === hostKey(m)),
    ) % 5;
  const places: Place[] = stations.flatMap((station) =>
    [null, ...station.data.catalog.projects].map((project) => ({
      station,
      project,
      key: placeKey(station.machine, project),
    })),
  );
  const picked = places.filter((p) => chosen.includes(p.key));
  const shown = picked.length ? picked : places.slice(0, 1);
  const inView = new Set(shown.map((p) => p.key));
  const multi = shown.length > 1;
  function show(keys: string[], visible: boolean) {
    const next = new Set([...chosen, ...inView]);
    for (const key of keys) visible ? next.add(key) : next.delete(key);
    if (places.some((p) => next.has(p.key))) setChosen([...next]);
  }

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
  function coveredBy(p: Place, group: string, harness: string) {
    const m = p.station.machine;
    const parent = parents(group).find((g) =>
      on(m, { group: g, project: p.project, harness }),
    );
    if (parent) return parent.split("/").at(-1)!;
    if (
      p.project !== null &&
      [group, ...parents(group)].some((g) =>
        on(m, { group: g, project: null, harness }),
      )
    )
      return "Home";
    return "";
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
  shapeNow.current = [
    view,
    multi && grouping,
    ...columns.map((h) => h.name),
    ...shown.map((p) => p.key),
    ...listed,
  ].join("\n");

  // Cells register what selecting them stages, so a drag can reuse it.
  const stageable = new Map<string, Row>();
  const targets = new Map<
    string,
    { station: Station; target: Target; active: boolean }
  >();
  function flip(key: string) {
    const row = stageable.get(key);
    setDraft((prev) => {
      const next = { ...prev };
      if (next[key]) delete next[key];
      else if (row) next[key] = row;
      return next;
    });
  }
  function update(key: string, row?: Row) {
    const next = { ...draft };
    if (row) next[key] = row;
    else delete next[key];
    setDraft(next);
  }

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
    const claim = new Set(Object.values(active?.claims ?? {}).flat());
    const excluded =
      active?.excluded ??
      (active ? Object.keys(members).filter((id) => !claim.has(id)) : []);
    const expected = Object.keys(members).filter(
      (id) => !excluded.includes(id),
    );
    const pending =
      active &&
      (active.copyUpdates?.length ||
        expected.length !== claim.size ||
        expected.some((id) => !claim.has(id)));
    const staged = draft[key]?.action;
    const state = pending ? "Changed" : active ? "Enabled" : "Off";
    const name = [group, describe(p), harness];
    const via = !active && !staged ? coveredBy(p, group, harness) : "";
    targets.set(key, { station, target, active: !!active });
    if (via)
      return (
        <td key={harness} className={gridCell} data-harness={harness}>
          <span
            className={viaCell}
            role="img"
            data-key={key}
            aria-label={[...name, "Provided by " + via].join(" · ")}
            title={"Provided by " + via + ". Change it there."}
          >
            <CornerDownRight />
            <span>{via}</span>
          </span>
        </td>
      );
    stageable.set(key, {
      station,
      target,
      action: active ? (pending ? "refresh" : "disable") : "enable",
      adopt: false,
      exclude: excluded,
    });
    const status = staged ? staging[staged] : state;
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
          aria-label={[...name, status].join(" · ")}
          title={
            staged
              ? "Staged · select again to unstage"
              : active
                ? pending
                  ? "Changes available · stage an update"
                  : "Enabled · stage deactivation"
                : "Stage activation"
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
          {!staged && state === "Enabled" && <Check />}
          {!staged && state === "Changed" && <RefreshCw />}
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
        <span className="text-[12.5px] font-semibold text-(--tone)">
          {machine.alias ? (
            <Server className="size-3.5" />
          ) : (
            <Monitor className="size-3.5" />
          )}
          {label(machine)}
        </span>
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
          <small className={labelCount}>{n.length} active</small>
        )}
      </div>
    );
  }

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
      { heading: "Readers and Deploy" },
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
  function cellItems(key: string, harness?: string, group?: string) {
    const items: MenuItem[] = [];
    const spot = targets.get(key);
    if (spot)
      items.push(
        {
          label: spot.active ? "Assignment details…" : "Enable with options…",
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
    if (m.kind === "collection") return collectionItems(m.group, m.place);
    return harnessItems(m.harness);
  }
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

  // The row of the collection opened from the library is marked.
  const mark = (g: string) =>
    g === initial && "shadow-[inset_3px_0_var(--purple)]";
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
    body = (
      <tbody>
        {listed.map((g) => (
          <tr
            key={g}
            data-group={g}
            ref={g === initial ? current : undefined}
            className={row}
          >
            <th scope="row" className={cn(gridRowHead, mark(g))}>
              {collection(g)}
            </th>
            {cells(shown[0], g)}
          </tr>
        ))}
      </tbody>
    );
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
        {shown.map((p) => (
          <tr key={p.key} className={row} data-group={g} data-place={p.key}>
            <th scope="row" className={gridRowHead}>
              {place(p, "row")}
            </th>
            {cells(p, g)}
          </tr>
        ))}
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
        {listed.map((g) => (
          <tr key={g} className={row} data-group={g} data-place={p.key}>
            <th scope="row" className={cn(gridRowHead, mark(g))}>
              {collection(g, p)}
            </th>
            {cells(p, g)}
          </tr>
        ))}
      </tbody>
    ));

  const connected = new Set(stations.map((s) => hostKey(s.machine)));
  const someHidden = view === "grid" && visibleGroups.length < groups.length;
  return (
    <>
      <div
        className="mb-3.5 flex flex-wrap items-center gap-x-3 gap-y-2.5"
        role="group"
        aria-label="Locations in view"
      >
        <b className="text-sm">Where</b>
        {stations.map((s) => (
          <div
            key={hostKey(s.machine)}
            className={cn(
              "flex flex-wrap items-center gap-1.5 rounded-[11px] border border-[color-mix(in_srgb,var(--tone)_40%,var(--line))] bg-[color-mix(in_srgb,var(--tone)_6%,var(--surface))] p-1.25",
              toneClass(tone(s.machine)),
            )}
          >
            <MachineChip machine={s.machine} tone={tone(s.machine)} />
            {places
              .filter((p) => p.station === s)
              .map((p) => {
                const visible = inView.has(p.key);
                const n = s.data.assignments.filter(
                  (a) =>
                    enabled(a.target.harness) && a.target.project === p.project,
                ).length;
                return (
                  <button
                    key={p.key}
                    className="h-7 gap-1.25 rounded-full border border-line bg-surface px-2.5 py-0 text-[12.5px] font-[560] text-ink hover:border-(--tone) disabled:opacity-100 aria-pressed:border-(--tone) aria-pressed:bg-[color-mix(in_srgb,var(--tone)_14%,var(--surface))] aria-pressed:text-(--tone) [&_small]:text-[11.5px] [&_small]:font-[550] [&_small]:text-muted aria-pressed:[&_small]:text-inherit [&_svg]:size-3.25"
                    aria-pressed={visible}
                    aria-label={describe(p)}
                    disabled={visible && shown.length === 1}
                    title={
                      visible && shown.length === 1
                        ? "At least one location stays in view"
                        : (visible ? "Hide " : "Show ") +
                          (p.project ?? "Home") +
                          " · " +
                          n +
                          " active"
                    }
                    onClick={() => show([p.key], !visible)}
                  >
                    {visible && <Check />}
                    {p.project ? p.project.split("/").at(-1) : "Home"}
                    <small>{n}</small>
                  </button>
                );
              })}
          </div>
        ))}
        {all
          .filter((m) => !connected.has(hostKey(m)))
          .map((m) => (
            <button
              key={hostKey(m)}
              className={connectButton}
              onClick={() => connect(m)}
            >
              <Plus />
              Connect {label(m)}
            </button>
          ))}
        <button
          className={addMachine}
          aria-haspopup="dialog"
          onClick={onAddMachine}
        >
          <Server />
          Add machine
        </button>
      </div>
      <div className="flex items-start gap-2.5">
        <div className="flex min-w-0 flex-1 flex-wrap items-center gap-x-2.5 gap-y-2">
          <label className="relative m-0 block max-w-65 flex-[1_1_160px] font-normal">
            <Search className="pointer-events-none absolute top-1/2 left-2.5 size-3.75 -translate-y-1/2 text-muted" />
            <input
              type="search"
              className="max-w-90 pl-8"
              aria-label="Filter collections"
              placeholder="Filter collections"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
            />
          </label>
          {view === "grid" && (
            <button
              className={cn(
                outline,
                "gap-1.5 aria-pressed:border-purple aria-pressed:bg-pale aria-pressed:text-purple [&_svg]:size-3.5",
              )}
              aria-pressed={onlyActive}
              onClick={() => setOnlyActive(!onlyActive)}
            >
              {onlyActive && <Check />}
              Only active
            </button>
          )}
          {view === "grid" && multi && (
            <div
              className={cn(seg, "w-max")}
              role="group"
              aria-label="Group rows"
            >
              {(["collection", "location"] as const).map((g) => (
                <button
                  key={g}
                  className={segButton}
                  aria-pressed={grouping === g}
                  onClick={() => setGrouping(g)}
                >
                  By {g}
                </button>
              ))}
            </div>
          )}
          {someHidden && (
            <button
              className={cn(columnsButton, "ml-auto")}
              aria-haspopup="menu"
              aria-expanded={!!menu?.end && menu.kind === "collection"}
              title="Choose which collection rows to show. You can also right-click the first column."
              onClick={(e) => openFrom(e, "collection")}
            >
              <Rows3 />
              Collections
              <small>
                {visibleGroups.length}/{groups.length}
              </small>
            </button>
          )}
          {view === "grid" && (
            <button
              className={cn(columnsButton, !someHidden && "ml-auto")}
              aria-haspopup="menu"
              aria-expanded={!!menu?.end && menu.kind === "harness"}
              title="Choose harnesses for Readers and Deploy. Change their order in Settings."
              onClick={(e) => openFrom(e, "harness")}
            >
              <Columns3 />
              Harnesses
              {columns.length < harnesses.length && (
                <small>
                  {columns.length}/{harnesses.length}
                </small>
              )}
            </button>
          )}
        </div>
        <ViewToggle
          view={view}
          onChange={setView}
          className="w-max flex-none"
        />
      </div>
      {view === "grid" ? (
        <ScrollTable
          bodyRef={scroller}
          onHeadContextMenu={contextMenu}
          head={
            <tr>
              <th className={cn(firstHeadCell, "w-[1%] max-w-none min-w-0")}>
                {!multi
                  ? "Collection"
                  : grouping === "collection"
                    ? "Collection · location"
                    : "Location · collection"}
              </th>
              {columns.map((h) => {
                const n = shown.reduce(
                  (sum, p) =>
                    sum +
                    p.station.data.assignments.filter(
                      (a) =>
                        a.target.harness === h.name &&
                        a.target.project === p.project,
                    ).length,
                  0,
                );
                return (
                  <th
                    key={h.name}
                    className={cn(headCell, "w-21 min-w-21 text-center")}
                    data-harness={h.name}
                    title={h.name + (n ? " · " + n + " active" : "")}
                  >
                    <HarnessLogo
                      name={h.name}
                      className="size-4.5 align-middle"
                    />
                    <span className="sr-only">{h.name}</span>
                    {n > 0 && (
                      <span className="ml-1.5 rounded-full bg-surface px-1.5 text-2xs tabular-nums">
                        {n}
                      </span>
                    )}
                  </th>
                );
              })}
            </tr>
          }
          table={{
            className: cn(matrix, "select-none"),
            onPointerDown: (e) => {
              if (e.button !== 0) return;
              const key = (e.target as Element).closest<HTMLElement>(
                "button[data-key]",
              )?.dataset.key;
              if (!key) return;
              paint.current = draft[key] ? "unstage" : "stage";
              flip(key);
            },
            onPointerOver: (e) => {
              if (!paint.current || !(e.buttons & 1)) return;
              const key = (e.target as Element).closest<HTMLElement>(
                "button[data-key]",
              )?.dataset.key;
              if (key && (paint.current === "stage") !== !!draft[key])
                flip(key);
            },
            onClick: (e) => {
              // Pointer presses stage on pointerdown; keys arrive as clicks.
              const key = (e.target as Element).closest<HTMLElement>(
                "button[data-key]",
              )?.dataset.key;
              if (key && e.detail === 0) flip(key);
            },
            onContextMenu: contextMenu,
          }}
        >
          {body}
        </ScrollTable>
      ) : (
        <div className="mt-4 grid gap-5">
          {shown.map((p) => {
            const items = p.station.data.assignments
              .filter(
                (a) =>
                  enabled(a.target.harness) &&
                  a.target.project === p.project &&
                  a.target.group.toLowerCase().includes(q),
              )
              .sort(
                (a, b) =>
                  a.target.group.localeCompare(b.target.group) ||
                  compare(a.target.harness, b.target.harness),
              );
            return (
              <section key={p.key}>
                <h3 className="mt-0 mb-2 flex items-center gap-2.5 text-base tracking-normal text-ink normal-case">
                  {place(p, "list")}
                  <em>{items.length}</em>
                </h3>
                {items.map((a) => (
                  <AssignmentRow
                    key={JSON.stringify(a.target)}
                    assignment={a}
                    memberships={p.station.data.memberships}
                    open={(t) => open(p.station, t)}
                  />
                ))}
                {!items.length && (
                  <p className={cn(change, placeholder)}>
                    {q
                      ? "No active collections match."
                      : "No collections are active here."}
                  </p>
                )}
              </section>
            );
          })}
        </div>
      )}
      {view === "grid" && (
        <div
          className="mx-0.5 mt-2.5 mb-0 flex flex-wrap gap-x-4.5 gap-y-1.5 text-xs text-muted [&>span]:inline-flex [&>span]:items-center [&>span]:gap-1.75"
          aria-hidden="true"
        >
          <span>
            <i className={cn(legendKey, "bg-mint text-green")}>
              <Check />
            </i>
            On
          </span>
          <span>
            <i className={cn(legendKey, "bg-warn-bg text-warn")}>
              <RefreshCw />
            </i>
            Update available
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
            Provided by Home or a parent
          </span>
          <span>
            <i className={cn(legendKey, stagedOn)}>
              <Plus />
            </i>
            Staged
          </span>
        </div>
      )}
      {error && (
        <p role="alert" className={alert}>
          {error}
        </p>
      )}
      {(view === "grid" || rows.length > 0) && (
        <div
          className={cn(
            "z-4 mt-4 flex flex-wrap items-center gap-x-3 gap-y-2 rounded-2xl border border-line bg-surface py-2.5 pr-3 pl-4 shadow-[0_8px_28px_#1620391f] dark:shadow-[0_8px_28px_#0006]",
            rows.length > 0 && "sticky bottom-3 z-5",
          )}
        >
          <h2 className="m-0 flex items-center gap-2 text-md">
            Staged changes<em>{rows.length}</em>
          </h2>
          <span className="min-w-0 flex-[1_1_200px] overflow-hidden text-[12.5px] text-ellipsis whitespace-nowrap text-muted">
            {rows.length
              ? rows
                  .map(
                    (r) =>
                      staging[r.action] +
                      " " +
                      r.target.group +
                      " → " +
                      r.target.harness +
                      " · " +
                      describe({
                        station: r.station,
                        project: r.target.project,
                        key: "",
                      }),
                  )
                  .join(" · ")
              : "Select a cell to stage a change, or drag across several. Nothing changes until you review and apply."}
          </span>
          {rows.length > 0 && (
            <>
              <button
                aria-expanded={details}
                onClick={() => setDetails(!details)}
              >
                {details ? "Hide options" : "Options"}
              </button>
              <button onClick={() => setDraft({})}>Clear all</button>
            </>
          )}
          <button className={primary} disabled={!rows.length} onClick={preview}>
            {rows.length
              ? "Review " +
                rows.length +
                (rows.length === 1 ? " destination" : " destinations")
              : "Review changes"}
          </button>
          {details && rows.length > 0 && (
            <div className="grid max-h-[min(40vh,360px)] basis-full gap-2.5 overflow-auto">
              {rows.map((row) => {
                const {
                  station: { machine, data },
                  target,
                } = row;
                const key = rowKey(machine, target);
                const active = index.get(key);
                const resources = new Map(
                  data.inventory.items.map((i) => [i.id, i]),
                );
                const omit = row.exclude ?? [];
                return (
                  <div key={key} className={card}>
                    <div className="flex flex-wrap items-center justify-between gap-2.5">
                      <b className="mr-auto inline-flex items-center gap-2 text-sm font-semibold">
                        <HarnessLogo name={target.harness} />
                        {target.group} · {target.harness} ·{" "}
                        {describe({
                          station: row.station,
                          project: target.project,
                          key,
                        })}
                      </b>
                      {active ? (
                        <SelectField
                          label="Assignment action"
                          className="h-8 w-auto max-w-62.5 text-xs"
                          value={row.action}
                          onChange={(next) =>
                            update(key, {
                              ...row,
                              action: next as Row["action"],
                              adopt: false,
                            })
                          }
                          options={[
                            { value: "disable", label: "Disable" },
                            { value: "refresh", label: "Update" },
                          ]}
                        />
                      ) : (
                        <span className="inline-flex h-6 items-center rounded-sm bg-pale px-2 text-xs font-semibold text-purple">
                          Enable
                        </span>
                      )}
                      <button className="shrink-0" onClick={() => update(key)}>
                        Remove
                      </button>
                    </div>
                    {row.action !== "disable" && (
                      <>
                        <details className={cn(memberList, "mt-2.5")}>
                          <summary className={memberSummary}>
                            Customize members ·{" "}
                            {omit.length
                              ? omit.length +
                                (omit.length === 1
                                  ? " exclusion"
                                  : " exclusions")
                              : "all included"}
                          </summary>
                          {Object.keys(data.memberships[target.group]).map(
                            (id) => (
                              <label
                                key={id}
                                className={cn(member, "my-1.5")}
                                title={id}
                              >
                                <input
                                  type="checkbox"
                                  checked={!omit.includes(id)}
                                  onChange={() =>
                                    update(key, {
                                      ...row,
                                      exclude: toggle(omit, id),
                                      adopt: false,
                                    })
                                  }
                                />
                                <MemberIcon
                                  item={resources.get(id)}
                                  catalog={data.catalog}
                                />
                                <span>{resources.get(id)?.name ?? id}</span>
                                <small>
                                  {resources.get(id)?.kind ?? "Missing"}
                                </small>
                              </label>
                            ),
                          )}
                        </details>
                        {!active?.expires && (
                          <label className={cn(adoptLabel, "[&_input]:mr-2")}>
                            <input
                              type="checkbox"
                              checked={row.adopt}
                              onChange={() =>
                                update(key, { ...row, adopt: !row.adopt })
                              }
                            />
                            Manage existing entries here. Adopted skill folders
                            move into the library and use symlinks.
                          </label>
                        )}
                      </>
                    )}
                  </div>
                );
              })}
            </div>
          )}
        </div>
      )}
      {menu && (
        <ContextMenu
          label={
            menu.kind === "cell"
              ? "Cell actions"
              : menu.kind === "collection"
                ? "Collection rows"
                : "Harness columns"
          }
          at={menu}
          items={menuItems(menu)}
          onClose={() => setMenu(undefined)}
        />
      )}
    </>
  );
}
