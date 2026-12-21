import { Check, Columns3, Rows3, Search } from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import { ScrollTable } from "../components/ScrollTable";
import {
  alert,
  change,
  cn,
  outline,
  placeholder,
  seg,
  segButton,
} from "../components/ui";
import { ViewToggle } from "../components/ViewToggle";
import { type Machine } from "../lib/hosts";
import { isStrings, useStored } from "../lib/stored";
import { type Target } from "../lib/types";
import { useHarnesses, usePreferences } from "../settings/preferences";
import { AssignmentRow } from "./Activation";
import {
  DeploymentLocations,
  useDeploymentLocations,
} from "./DeploymentLocations";
import { DeploymentMenu, useGridMenu } from "./DeploymentMenu";
import { DeploymentReview } from "./DeploymentReview";
import { buildDeploymentRows, GridLegend } from "./deploymentRows";
import { StagedChanges } from "./StagedChanges";
import { type Station } from "./stations";
import { firstHeadCell, headCell, matrix } from "./styles";
import { useDeploymentDraft } from "./useDeploymentDraft";

const columnsButton = cn(
  outline,
  "flex-none gap-1.5 text-sm [&_small]:text-[11.5px] [&_small]:text-muted [&_small]:tabular-nums [&_svg]:w-3.75 [&_svg]:text-muted",
);

type Props = {
  manageHarnesses: () => void;
  stations: Station[];
  all: Machine[];
  initial: string;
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
  connect,
  open,
  setBusy,
  changed,
}: Props) {
  const layout = useHarnesses(stations[0].data.harnesses);
  const { visible: columns, ordered: harnesses, enabled, compare } = layout;
  const { draft, setDraft, plans, setPlans, rows, preview, error, update } =
    useDeploymentDraft(stations, enabled, setBusy);
  const locations = useDeploymentLocations(stations, all);
  const { multi, shown } = locations;
  const { menu, setMenu, openFrom, contextMenu } = useGridMenu();
  const [hiddenGroups, setHiddenGroups] = useStored(
    "deploy:hidden-collections",
    [],
    isStrings,
  );
  const {
    hiddenHarnesses: [, setHidden],
    grouping: [grouping, setGrouping],
    deployView: [view, setView],
  } = usePreferences();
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

  const model = buildDeploymentRows({
    stations,
    locations,
    columns,
    hiddenGroups,
    setHiddenGroups,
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
    stacked,
    current,
    enabled,
  });
  const { groups, visibleGroups, listed, stageable, body, index, place, q } =
    model;
  shapeNow.current = [
    view,
    multi && grouping,
    ...columns.map((h) => h.name),
    ...shown.map((p) => p.key),
    ...listed,
  ].join("\n");

  function flip(key: string) {
    const row = stageable.get(key);
    setDraft((prev) => {
      const next = { ...prev };
      if (next[key]) delete next[key];
      else if (row) next[key] = row;
      return next;
    });
  }
  const someHidden = view === "grid" && visibleGroups.length < groups.length;
  return (
    <>
      <DeploymentLocations
        stations={stations}
        all={all}
        enabled={enabled}
        connect={connect}
        locations={locations}
      />{" "}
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
      {view === "grid" && <GridLegend />}{" "}
      {error && (
        <p role="alert" className={alert}>
          {error}
        </p>
      )}
      {(view === "grid" || rows.length > 0) && (
        <StagedChanges
          rows={rows}
          index={index}
          update={update}
          preview={preview}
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
          open={open}
        />
      )}
    </>
  );
}
