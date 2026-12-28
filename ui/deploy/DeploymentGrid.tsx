import { Prose } from "../components/Prose";
import {
  LayoutGrid,
  RefreshCw,
  Search,
  SlidersHorizontal,
  FolderCheck,
} from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import { ScrollTable } from "../components/ScrollTable";
import { ShowMore, step } from "../components/ShowMore";
import {
  alert,
  change,
  cn,
  empty,
  outline,
  placeholder,
  primary,
} from "../components/ui";
import { ViewToggle } from "../components/ViewToggle";
import { type Machine } from "../lib/hosts";
import { type Target } from "../lib/types";
import type { Activity } from "../library/activity";
import {
  useClosedFolders,
  useFoldedRows,
  useHarnesses,
  usePreferences,
} from "../settings/preferences";
import { AssignmentRow } from "./Activation";
import {
  DeploymentLocations,
  useDeploymentLocations,
} from "./DeploymentLocations";
import { DeploymentMenu, useGridMenu } from "./DeploymentMenu";
import { DeploymentReview } from "./DeploymentReview";
import { buildDeploymentRows, GridLegend } from "./deploymentRows";
import { Profiles } from "./Profiles";
import { StagedChanges } from "./StagedChanges";
import { changeCount } from "./PlannedChanges";
import { rowKey, type Row, type Station } from "./stations";
import { firstHeadCell, headCell, matrix } from "./styles";
import { refresh, removal, waiting } from "./updates";
import { useDeploymentDraft } from "./useDeploymentDraft";

/** How to make the first collection. */
export type Start = {
  create: () => void;
  suggest?: () => void;
  /** Where to get resources, while the library has none. */
  find?: { add: () => void; discover: () => void };
};
type Props = {
  manageHarnesses: () => void;
  addProject: () => void;
  start: Start;
  /** Opens suggestions for projects. */
  suggest: () => void;
  /** Deployments chosen on another tab, to review here at once. */
  staged?: Row[];
  reviewed: () => void;
  stations: Station[];
  activity?: Activity;
  all: Machine[];
  initial: string;
  connect: (m: Machine) => void;
  open: (station: Station, target: Target) => void;
  setBusy: (v: boolean) => void;
  changed: (s: Station) => void;
  setReceipt: (text: string) => void;
};
export function DeploymentGrid({
  stations,
  activity,
  all,
  initial,
  manageHarnesses,
  addProject,
  start,
  suggest,
  staged,
  reviewed,
  connect,
  open,
  setBusy,
  changed,
  setReceipt,
}: Props) {
  const layout = useHarnesses(stations[0].data.harnesses);
  const { visible: columns, ordered: harnesses, enabled, compare } = layout;
  const { draft, setDraft, plans, setPlans, rows, preview, error, update } =
    useDeploymentDraft(stations, enabled, setBusy);
  const locations = useDeploymentLocations(stations, all);
  const { multi, shown } = locations;
  const { menu, setMenu, openFrom, contextMenu } = useGridMenu();
  const {
    hiddenHarnesses: [, setHidden],
    hiddenCollections: [hiddenGroups, setHiddenGroups],
    grouping: [grouping, setGrouping],
    collectionSort: [sort],
    deployView: [view, setView],
  } = usePreferences();
  const collections = [
    ...new Set(stations.flatMap((s) => s.data.catalog.groups)),
  ];
  const [closed, setClosed] = useClosedFolders(collections);
  const rowState = useFoldedRows(collections);
  // The collection opened from the library shows its locations for now.
  const [peek, setPeek] = useState(initial);
  const folded = (g: string) => g !== peek && rowState.folded(g);
  function fold(g: string) {
    if (g === peek) setPeek("");
    if (g !== peek || !rowState.folded(g)) rowState.fold(g);
  }
  const [limit, setLimit] = useState(step);
  const [query, setQuery] = useState("");
  const [onlyActive, setOnlyActive] = useState(false);
  const [details, setDetails] = useState(false);
  const [stacked, setStacked] = useState(false);
  const paint = useRef<"stage" | "unstage">(undefined);
  const current = useRef<HTMLTableRowElement>(null);
  const scroller = useRef<HTMLDivElement>(null);
  const oneLine = useRef(0);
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
    // They may have been chosen from a scan that is still on its way here.
    const scanned = (row: Row) =>
      stations.some((s) => s.data.version === row.station.data.version);
    if (!staged?.every(scanned)) return;
    reviewed();
    locations.reveal(staged);
    void preview(staged);
  }, [staged, stations]);
  useEffect(() => {
    setPeek(initial);
    current.current?.scrollIntoView({ block: "nearest" });
  }, [initial]);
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
  if (plans)
    return (
      <DeploymentReview
        plans={plans}
        changed={changed}
        setBusy={setBusy}
        applied={(reviews) => {
          const n = reviews.reduce((sum, r) => sum + changeCount(r), 0);
          setPlans(undefined);
          setDraft({});
          setReceipt(
            `Applied ${n === 1 ? "1 change" : n + " changes"}${reviews.length > 1 ? ` on ${reviews.length} machines` : ""}. You can undo this in History.`,
          );
        }}
        back={() => {
          setPlans(undefined);
          if (plans.some((p) => !stations.includes(p.station))) setDraft({});
        }}
      />
    );

  const where = (
    <DeploymentLocations
      stations={stations}
      all={all}
      enabled={enabled}
      connect={connect}
      addProject={addProject}
      locations={locations}
    />
  );
  if (stations.every((s) => !s.data.catalog.groups.length))
    return (
      <>
        {all.length > stations.length && where}
        <div className={cn(empty, "max-w-[430px]")}>
          <LayoutGrid />
          <h2>Nothing to deploy yet</h2>
          <p>
            {start.find
              ? "Your library is empty. Add a folder of skills or install some from Discover first."
              : "Put skills, MCP servers and other files in a collection. Then choose the harnesses and projects that get it."}
          </p>
          <div className="mt-1 flex flex-wrap justify-center gap-2">
            {start.find ? (
              <>
                <button className={primary} onClick={start.find.add}>
                  Add folder
                </button>
                <button className={outline} onClick={start.find.discover}>
                  Browse Discover
                </button>
              </>
            ) : (
              <>
                {start.suggest && (
                  <button className={primary} onClick={start.suggest}>
                    Suggest collections
                  </button>
                )}
                <button className={outline} onClick={start.create}>
                  New collection
                </button>
              </>
            )}
          </div>
        </div>
      </>
    );

  const model = buildDeploymentRows({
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
    stageRow(keys, undo) {
      setDraft((prev) => {
        const next = { ...prev };
        for (const key of keys) {
          if (undo || next[key]?.action === "disable") delete next[key];
          else if (!next[key]) next[key] = stageable.get(key)!;
        }
        return next;
      });
    },
    initial,
    grouping,
    sort,
    activity,
    stacked,
    current,
    enabled,
    limit,
  });
  const {
    groups,
    visibleGroups,
    listed,
    drawn,
    stageable,
    body,
    index,
    place,
    q,
  } = model;
  shapeNow.current = [
    view,
    multi && grouping,
    ...columns.map((h) => h.name),
    ...shown.map((p) => p.key),
    ...listed,
    ...listed.filter(folded),
  ].join("\n");
  const foldable = multi && grouping === "collection" && listed.length > 0;

  const review = (extra?: Row[], only?: boolean) => {
    setReceipt("");
    void preview(extra, only);
  };
  function flip(key: string) {
    const row = stageable.get(key);
    setDraft((prev) => {
      const next = { ...prev };
      if (next[key]) delete next[key];
      else if (row) next[key] = row;
      return next;
    });
  }
  // Updates count everywhere, also where the grid isn't looking.
  const updates = stations
    .flatMap((s) => waiting(s.data, enabled).map((a) => refresh(s, a)))
    .filter((r) => !draft[rowKey(r.station.machine, r.target)]);
  // The button says when the grid leaves something out.
  const narrowed =
    onlyActive ||
    visibleGroups.length < groups.length ||
    columns.length < harnesses.length;
  return (
    <>
      {where}
      <div className="flex items-start gap-2.5">
        <div className="flex min-w-0 flex-1 flex-wrap items-center gap-x-2.5 gap-y-2">
          <label className="relative m-0 block max-w-65 flex-[1_1_130px] font-normal">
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
              className={cn(outline, narrowed && "border-purple text-purple")}
              aria-haspopup="menu"
              aria-expanded={menu?.kind === "display"}
              title="Choose which rows and harnesses the grid shows"
              onClick={(e) => openFrom(e, "display")}
            >
              <SlidersHorizontal />
              Display
            </button>
          )}
        </div>
        {updates.length > 0 && (
          <button
            className={outline}
            title={updates
              .map((r) => `${r.target.group} for ${r.target.harness}`)
              .join("\n")}
            onClick={() => review(updates)}
          >
            <RefreshCw />
            Review {updates.length}{" "}
            {updates.length === 1 ? "update" : "updates"}
          </button>
        )}
        <button
          className={outline}
          title="Pick what suits each project from your library"
          onClick={suggest}
        >
          <FolderCheck />
          Suggest for projects
        </button>
        <Profiles
          station={stations[0]}
          named={all.length > 1}
          switchTo={(profile, rows) => {
            const shown = rows.filter((r) => enabled(r.target.harness));
            const hidden = new Set(
              rows
                .filter((r) => !shown.includes(r))
                .map((r) => r.target.harness),
            );
            review(shown, true);
            if (hidden.size)
              setReceipt(
                `${new Intl.ListFormat("en").format(hidden)} ${hidden.size === 1 ? "is" : "are"} hidden, so ${profile.name} changes nothing there.`,
              );
          }}
          changed={changed}
          setBusy={setBusy}
        />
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
                {multi && grouping === "location" ? "Location" : "Collection"}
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
                    className={cn(
                      headCell,
                      "w-21 min-w-21 px-1 py-2 text-center font-normal",
                    )}
                    data-harness={h.name}
                    title={
                      n === 1
                        ? "1 collection deployed to " + h.name
                        : n + " collections deployed to " + h.name
                    }
                  >
                    <HarnessLogo name={h.name} className="size-4.5" />
                    <span className="mt-1 block text-2xs leading-3.5">
                      {h.name}
                    </span>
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
              // Only a direct click takes over files that are already there.
              if (
                key &&
                !stageable.get(key)?.adopt &&
                (paint.current === "stage") !== !!draft[key]
              )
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
                  groups.indexOf(a.target.group) -
                    groups.indexOf(b.target.group) ||
                  compare(a.target.harness, b.target.harness),
              );
            return (
              <section key={p.key}>
                <h3 className="mt-0 mb-2 flex items-center gap-2.5 text-base tracking-normal text-ink normal-case">
                  {place(p, "list")}
                  {items.length > 0 && <em>{items.length}</em>}
                  {items.length > 1 && !q && (
                    <button
                      className="-my-2 ml-auto text-sm font-normal"
                      onClick={() =>
                        review(items.map((a) => removal(p.station, a.target)))
                      }
                    >
                      Remove all
                    </button>
                  )}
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
                      ? "No deployed collections match."
                      : "Nothing is deployed here."}
                  </p>
                )}
              </section>
            );
          })}
        </div>
      )}
      {view === "grid" && (
        <ShowMore total={listed.length} shown={drawn.length} show={setLimit} />
      )}
      {view === "grid" && listed.length > 0 && <GridLegend seen={model.seen} />}
      {error && (
        <p role="alert" className={alert}>
          <Prose>{error}</Prose>
        </p>
      )}
      {!rows.length && view === "grid" && (
        <p className="mx-0.5 mt-3 mb-0 text-sm">
          {foldable && "Select a collection to show or hide its locations. "}
          Select a cell to deploy a collection there, or{" "}
          {foldable ? "a location" : "a row's name"} to deploy it to every
          harness. You can review the changes before anything is written.
        </p>
      )}
      {rows.length > 0 && (
        <StagedChanges
          rows={rows}
          index={index}
          update={update}
          preview={() => review()}
          details={details}
          setDetails={setDetails}
          clear={() => setDraft({})}
        />
      )}
      {menu && (
        <DeploymentMenu
          menu={menu}
          setMenu={setMenu}
          model={model}
          locations={locations}
          layout={layout}
          manageHarnesses={manageHarnesses}
          setHidden={setHidden}
          hiddenGroups={hiddenGroups}
          setHiddenGroups={setHiddenGroups}
          grouping={grouping}
          setGrouping={setGrouping}
          allFolded={foldable ? listed.every(folded) : undefined}
          foldAll={(all) => {
            setPeek("");
            rowState.foldAll(all);
          }}
          onlyActive={onlyActive}
          setOnlyActive={setOnlyActive}
          open={open}
        />
      )}
    </>
  );
}
