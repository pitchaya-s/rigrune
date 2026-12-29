import { LayoutGrid, RefreshCw, Search } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { Prose } from "../components/Prose";
import { alert, cn, empty, outline, primary } from "../components/ui";
import { ViewToggle } from "../components/ViewToggle";
import type { Machine } from "../lib/hosts";
import type { Target } from "../lib/types";
import type { Activity } from "../library/activity";
import { useHarnesses, usePreferences } from "../settings/preferences";
import { DeploymentGrid } from "./DeploymentGrid";
import {
  DeploymentLocations,
  placeKey,
  useDeploymentLocations,
} from "./DeploymentLocations";
import { DeploymentReview } from "./DeploymentReview";
import { readLooks } from "./looks";
import { PlaceList, useListState } from "./PlaceList";
import { foundOn, nameOf, Places } from "./Places";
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
  find: (query: string) => void;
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

  if (stations.every((s) => !s.data.catalog.groups.length))
    return (
      <>
        {all.length > stations.length && (
          <DeploymentLocations
            stations={stations}
            all={all}
            enabled={enabled}
            connect={connect}
            addProject={addProject}
            locations={locations}
          />
        )}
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

  const looks = readLooks(stations, draft);
  const review = (extra?: Row[], only?: boolean) => {
    setReceipt("");
    void preview(extra, only);
  };
  // Updates count everywhere, also where the page isn't looking.
  const updates = stations
    .flatMap((s) => waiting(s.data, enabled).map((a) => refresh(s, a)))
    .filter((r) => !draft[rowKey(r.station.machine, r.target)]);
  const places = [...locations.places, ...stations.flatMap(foundOn)];
  const place = places.find((p) => p.key === last) ?? places[0];
  /** The search field and what is beside it, the same in both views. */
  const toolbar = (label: string, beside?: ReactNode) => (
    <div className="flex items-start gap-2.5">
      <div className="flex min-w-0 flex-1 flex-wrap items-center gap-x-2.5 gap-y-2">
        <label
          className={cn(
            "relative m-0 block flex-[1_1_130px] font-normal",
            view === "grid" ? "max-w-65" : "max-w-150",
          )}
        >
          <Search className="pointer-events-none absolute top-1/2 left-2.5 size-3.75 -translate-y-1/2 text-muted" />
          <input
            type="search"
            className="w-full max-w-none pl-8"
            aria-label={label}
            placeholder={label}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
        </label>
        {beside}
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
          Review {updates.length} {updates.length === 1 ? "update" : "updates"}
        </button>
      )}
      <Profiles
        station={stations[0]}
        named={all.length > 1}
        switchTo={(profile, rows) => {
          const shown = rows.filter((r) => enabled(r.target.harness));
          const hidden = new Set(
            rows.filter((r) => !shown.includes(r)).map((r) => r.target.harness),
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
      <ViewToggle view={view} onChange={setView} className="w-max flex-none" />
    </div>
  );
  return (
    <>
      {view === "grid" ? (
        <DeploymentGrid
          stations={stations}
          activity={activity}
          all={all}
          initial={initial}
          locations={locations}
          layout={layout}
          looks={looks}
          draft={draft}
          setDraft={setDraft}
          query={query}
          toolbar={(beside) => toolbar("Filter collections", beside)}
          manageHarnesses={manageHarnesses}
          addProject={addProject}
          connect={connect}
          open={open}
          list={() => setView("list")}
          onlyActive={onlyActive}
          setOnlyActive={setOnlyActive}
        />
      ) : (
        <>
          {toolbar(`Search your library to add to ${nameOf(place)}`)}
          <div className="@container mt-5">
            <div className="grid grid-cols-[210px_minmax(0,1fr)] items-start gap-7 @max-[900px]:grid-cols-[180px_minmax(0,1fr)] @max-[900px]:gap-5 @max-[760px]:grid-cols-1">
              <Places
                stations={stations}
                all={all}
                locations={locations}
                open={place}
                show={setLast}
                staged={rows}
                enabled={enabled}
                connect={connect}
                addProject={addProject}
              />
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
                show={setLast}
                find={find}
                open={open}
                openCollection={openCollection}
              />
            </div>
          </div>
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
