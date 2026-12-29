import { SlidersHorizontal } from "lucide-react";
import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import { ScrollTable } from "../components/ScrollTable";
import { ShowMore, step } from "../components/ShowMore";
import { change, cn, outline, placeholder } from "../components/ui";
import { type Machine } from "../lib/hosts";
import { type Target } from "../lib/types";
import type { Activity } from "../library/activity";
import {
  useClosedFolders,
  useFoldedRows,
  useHarnesses,
  usePreferences,
} from "../settings/preferences";
import { GridLegend } from "./Cell";
import { DeploymentLocations, type Locations } from "./DeploymentLocations";
import { DeploymentMenu, useGridMenu } from "./DeploymentMenu";
import { buildDeploymentRows } from "./deploymentRows";
import type { Looks } from "./looks";
import { type Row, type Station } from "./stations";
import { firstHeadCell, headCell, matrix } from "./styles";

type Props = {
  stations: Station[];
  activity?: Activity;
  all: Machine[];
  /** The collection someone came here with. */
  initial: string;
  locations: Locations;
  layout: ReturnType<typeof useHarnesses>;
  looks: Looks;
  draft: Record<string, Row>;
  setDraft: (
    change: (prev: Record<string, Row>) => Record<string, Row>,
  ) => void;
  query: string;
  /** Draws the toolbar with something of the grid's own in it. */
  toolbar: (beside: ReactNode) => ReactNode;
  manageHarnesses: () => void;
  addProject: () => void;
  connect: (m: Machine) => void;
  open: (station: Station, target: Target) => void;
  /** Goes to the list, where collections are added. */
  list: () => void;
  onlyActive: boolean;
  setOnlyActive: (only: boolean) => void;
};
/** Collections against harnesses, for one place or several side by side. */
export function DeploymentGrid({
  stations,
  activity,
  all,
  initial,
  locations,
  layout,
  looks,
  draft,
  setDraft,
  query,
  toolbar,
  manageHarnesses,
  addProject,
  connect,
  open,
  list,
  onlyActive,
  setOnlyActive,
}: Props) {
  const { visible: columns, ordered: harnesses, enabled } = layout;
  const { multi, shown } = locations;
  const { menu, setMenu, openFrom, contextMenu } = useGridMenu();
  const {
    hiddenHarnesses: [, setHidden],
    hiddenCollections: [hiddenGroups, setHiddenGroups],
    grouping: [grouping, setGrouping],
    collectionSort: [sort],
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
  }, []);
  const model = buildDeploymentRows({
    stations,
    looks,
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
  const { groups, visibleGroups, listed, drawn, stageable, body } = model;
  shapeNow.current = [
    multi && grouping,
    ...columns.map((h) => h.name),
    ...shown.map((p) => p.key),
    ...listed,
    ...listed.filter(folded),
  ].join("\n");
  const bare = onlyActive && !query.trim() && !listed.length;
  const foldable = multi && grouping === "collection" && listed.length > 0;

  function flip(key: string) {
    const row = stageable.get(key);
    setDraft((prev) => {
      const next = { ...prev };
      if (next[key]) delete next[key];
      else if (row) next[key] = row;
      return next;
    });
  }
  // The button says when the grid leaves something out.
  const narrowed =
    visibleGroups.length < groups.length || columns.length < harnesses.length;
  return (
    <>
      <DeploymentLocations
        stations={stations}
        all={all}
        enabled={enabled}
        connect={connect}
        addProject={addProject}
        locations={locations}
      />
      {toolbar(
        <button
          className={cn(outline, narrowed && "border-purple text-purple")}
          aria-haspopup="menu"
          aria-expanded={menu?.kind === "display"}
          title="Choose which rows and harnesses the grid shows"
          onClick={(e) => openFrom(e, "display")}
        >
          <SlidersHorizontal />
          Display
        </button>,
      )}
      {bare ? (
        <p className={cn(change, placeholder, "mt-4")}>
          Nothing is deployed here.{" "}
          <button
            className="inline min-h-0 rounded-sm p-0 text-purple hover:bg-transparent hover:underline"
            onClick={list}
          >
            Add collections in the list
          </button>
          {", or show all of them with Display."}
        </p>
      ) : (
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
      )}
      <ShowMore total={listed.length} shown={drawn.length} show={setLimit} />
      {listed.length > 0 && <GridLegend seen={model.seen} />}
      {!bare && (
        <p className="mx-0.5 mt-3 mb-0 text-sm">
          {foldable && "Select a collection to show or hide its locations. "}
          Select a cell to deploy a collection there, or{" "}
          {foldable ? "a location" : "a row's name"} to deploy it to every
          harness. You can review the changes before anything is written.
        </p>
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
