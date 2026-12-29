import { LayoutGrid, RefreshCw } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { Prose } from "../components/Prose";
import { alert, cn, empty, outline, primary, toolbar } from "../components/ui";
import { Pane, PaneItem } from "../components/Pane";
import { SearchBox } from "../components/SearchBox";
import { PageHeader } from "../components/WorkspacePanels";
import type { Entry } from "../discover/catalog";
import type { Machine } from "../lib/hosts";
import type { Target } from "../lib/types";
import type { Activity } from "../library/activity";
import { useHarnesses, usePreferences } from "../settings/preferences";
import { DeploymentGrid } from "./DeploymentGrid";
import { placeKey, useDeploymentLocations } from "./DeploymentLocations";
import { DeploymentReview } from "./DeploymentReview";
import { readLooks } from "./looks";
import { PlaceList, useListState } from "./PlaceList";
import { foundOn, nameOf, Places } from "./Places";
import { short } from "../app/navigation";
import { changeCount } from "./PlannedChanges";
import { Profiles } from "./Profiles";
import { StagedChanges } from "./StagedChanges";
import { rowKey, type Row, type Station } from "./stations";
import { refresh, waiting } from "./updates";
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
  /** Searches Discover. */
  find: (query: string, entry?: Entry) => void;
  /** Deployments chosen on another tab, to review here at once. */
  staged?: Row[];
  reviewed: () => void;
  stations: Station[];
  activity?: Activity;
  all: Machine[];
  initial: string;
  /** The place that the list is about, by its key. */
  last: string;
  setLast: (key: string) => void;
  connect: (m: Machine) => void;
  open: (station: Station, target: Target) => void;
  openCollection: (group: string) => void;
  setBusy: (v: boolean) => void;
  changed: (s: Station) => void;
  setReceipt: (text: string) => void;
  /** Whether this is what the page shows. The sidebar shows the places also
   * beside the other pages of Deploy. */
  active: boolean;
  /** Comes back here from one of those. */
  enter: () => void;
  /** Those pages, listed below the places. */
  below: ReactNode;
  messages: ReactNode;
};

/** What is deployed where: one place at a time as a list, or side by side in
 * a grid. Both change the same draft, which is reviewed as a whole. */
export function Deployments({
  stations,
  activity,
  all,
  initial,
  last,
  setLast,
  manageHarnesses,
  addProject,
  start,
  find,
  staged,
  reviewed,
  connect,
  open,
  openCollection,
  setBusy,
  changed,
  setReceipt,
  active,
  enter,
  below,
  messages,
}: Props) {
  const layout = useHarnesses(stations[0].data.harnesses);
  const { visible, enabled } = layout;
  const { draft, setDraft, plans, setPlans, rows, preview, error, update } =
    useDeploymentDraft(stations, enabled, setBusy);
  const locations = useDeploymentLocations(stations, all);
  const {
    collectionSort: [sort],
    deployView: [view, setView],
  } = usePreferences();
  const state = useListState();
  const [query, setQuery] = useState("");
  const [details, setDetails] = useState(false);
  // A library can have far more collections than anyone deploys.
  const [onlyActive, setOnlyActive] = useState(true);
  useEffect(() => {
    // They may have been chosen from a scan that is still on its way here.
    const scanned = (row: Row) =>
      stations.some((s) => s.data.version === row.station.data.version);
    if (!staged?.every(scanned)) return;
    reviewed();
    locations.reveal(staged);
    if (staged[0])
      setLast(placeKey(staged[0].station.machine, staged[0].target.project));
    void preview(staged);
  }, [staged, stations]);
  const places = [...locations.places, ...stations.flatMap(foundOn)];
  const place = places.find((p) => p.key === last) ?? places[0];
  const grid = view === "grid";
  function leave() {
    setPlans(undefined);
    if (plans?.some((p) => !stations.includes(p.station))) setDraft({});
  }
  /** Opens a place, or all of them side by side. */
  function visit(key?: string) {
    leave();
    setQuery("");
    setView(key ? "list" : "grid");
    if (key) setLast(key);
    enter();
  }
  const pane = (
    <Pane title="Deploy">
      <PaneItem
        icon={<LayoutGrid />}
        label="Everywhere"
        title="Every place side by side"
        current={active && grid}
        onClick={() => visit()}
      />
      <Places
        stations={stations}
        all={all}
        locations={locations}
        open={active && !grid ? place.key : undefined}
        show={visit}
        staged={rows}
        enabled={enabled}
        connect={connect}
        addProject={addProject}
      />
      {below}
    </Pane>
  );
  const header = (bar?: ReactNode, buttons?: ReactNode) => (
    <>
      {pane}
      <PageHeader
        scrolls
        title={grid ? "Everywhere" : nameOf(place)}
        beside={
          !grid &&
          place.project && (
            <code
              className="min-w-0 truncate text-xs text-muted"
              title={place.project}
            >
              {short(place.project, place.station.data.home)}
            </code>
          )
        }
        below={
          <>
            {bar && <div className={toolbar}>{bar}</div>}
            {messages}
          </>
        }
      >
        {buttons}
      </PageHeader>
    </>
  );
  if (plans)
    return (
      <>
        {header()}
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
          back={leave}
        />
      </>
    );

  if (stations.every((s) => !s.data.catalog.groups.length))
    return (
      <>
        {header()}
        <div className={cn(empty, "max-w-[430px]")}>
          <LayoutGrid />
          <h2>Nothing to deploy yet</h2>
          <p>
            {start.find
              ? "Your library is empty. Discover starts with what public projects like yours use. You can also add a folder of skills."
              : "Put skills, MCP servers and other files in a collection. Then choose the harnesses and projects that get it."}
          </p>
          <div className="mt-1 flex flex-wrap justify-center gap-2">
            {start.find ? (
              <>
                <button className={primary} onClick={start.find.discover}>
                  Browse Discover
                </button>
                <button className={outline} onClick={start.find.add}>
                  Add folder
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

  const looks = readLooks(stations, draft);
  const review = (extra?: Row[], only?: boolean) => {
    setReceipt("");
    void preview(extra, only);
  };
  // Updates count everywhere, also where the page isn't looking.
  const updates = stations
    .flatMap((s) => waiting(s.data, enabled).map((a) => refresh(s, a)))
    .filter((r) => !draft[rowKey(r.station.machine, r.target)]);
  const buttons = (
    <>
      {updates.length > 0 && (
        <button
          className={outline}
          title={updates
            .map((r) => `${r.target.group} for ${r.target.harness}`)
            .join("\n")}
          onClick={() => review(updates)}
        >
          <RefreshCw />
          Review {updates.length} {updates.length === 1 ? "update" : "updates"}
        </button>
      )}
      {/* A profile is about Home, so a project has none. */}
      {(grid || place.key === places[0].key) && (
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
      )}
    </>
  );
  return (
    <>
      {grid ? (
        <DeploymentGrid
          stations={stations}
          activity={activity}
          initial={initial}
          locations={locations}
          layout={layout}
          looks={looks}
          draft={draft}
          setDraft={setDraft}
          query={query}
          header={(filters) =>
            header(
              <>
                <SearchBox
                  label="Search collections"
                  value={query}
                  onChange={setQuery}
                />
                {filters}
              </>,
              buttons,
            )
          }
          manageHarnesses={manageHarnesses}
          open={open}
          visit={visit}
          onlyActive={onlyActive}
          setOnlyActive={setOnlyActive}
        />
      ) : (
        <>
          {header(
            <SearchBox
              label={`Search your library to add to ${nameOf(place)}`}
              className="max-w-110"
              value={query}
              onChange={setQuery}
            />,
            buttons,
          )}
          <PlaceList
            key={place.key}
            place={place}
            state={state}
            looks={looks}
            draft={draft}
            setDraft={setDraft}
            visible={visible}
            query={query}
            sort={sort}
            activity={activity}
            initial={initial}
            show={visit}
            find={find}
            open={open}
            openCollection={openCollection}
          />
        </>
      )}
      {error && (
        <p role="alert" className={alert}>
          <Prose>{error}</Prose>
        </p>
      )}
      {rows.length > 0 && (
        <StagedChanges
          rows={rows}
          index={looks.index}
          update={update}
          preview={() => review()}
          details={details}
          setDetails={setDetails}
          clear={() => setDraft({})}
        />
      )}
    </>
  );
}
