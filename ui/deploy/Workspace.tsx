import { PageHeader } from "../components/WorkspacePanels";
import { PaneHeading, PaneItem } from "../components/Pane";
import { useEffect, useState } from "react";
import {
  ArrowLeftRight,
  GitBranch,
  Monitor,
  ShieldBan,
  Plus,
  SlidersHorizontal,
  ArrowLeft,
} from "lucide-react";
import { AddMachineDialog } from "../app/AddMachineDialog";
import { Activation } from "./Activation";
import { call, checkSnapshot, local, type Machine } from "../lib/hosts";
import type { Activity } from "../library/activity";
import { useStored } from "../lib/stored";
import type { Snapshot, Target } from "../lib/types";
import { useHarnesses } from "../settings/preferences";
import { placeKey } from "./DeploymentLocations";
import { MachineStatus } from "./MachineStatus";
import { Compare } from "./Compare";
import { Config } from "./Config";
import { GitSync } from "./GitSync";
import type { Suggested } from "./git";
import { Permissions } from "./Permissions";
import { Deployments, type Start } from "./Deployments";
import { hostKey, readStation, type Row, type Station } from "./stations";
import { nameOf } from "./Places";
import { alert, change, cn, goBack, primary } from "../components/ui";

/** The pages beside the places, with their names. */
const pages = {
  Config: ["Config", SlidersHorizontal],
  Permissions: ["Permissions", ShieldBan],
  Machines: ["Machines", Monitor],
  Compare: ["Compare machines", ArrowLeftRight],
  Git: ["Git sync", GitBranch],
} as const;
export type Mode = "Deploy" | keyof typeof pages;
type Props = {
  manageHarnesses: () => void;
  addProject: () => void;
  start: Start;
  /** Searches Discover. */
  find: (query: string) => void;
  /** Shows a collection in the library. */
  openCollection: (group: string) => void;
  /** Deployments to review on the Deploy tab, chosen somewhere else. */
  staged?: Row[];
  setStaged: (rows?: Row[]) => void;
  mode: Mode;
  setMode: (next: Mode) => void;
  activation?: Target;
  selectAssignment: (target?: Target) => void;
  remember: (machines: Machine[]) => void;
  current: Station;
  activity?: Activity;
  known: Machine[];
  initial: string;
  busy: boolean;
  setBusy: (v: boolean) => void;
  changed: (snapshot: Snapshot) => void;
};
export function Workspace({
  mode,
  setMode,
  activation,
  selectAssignment,
  remember,
  current,
  activity,
  known,
  initial,
  manageHarnesses,
  addProject,
  start,
  find,
  openCollection,
  staged,
  setStaged,
  busy,
  setBusy,
  changed,
}: Props) {
  const [stations, setStations] = useState([current]);
  const { enabled } = useHarnesses(current.data.harnesses);
  // Assignment details on another machine. The library opens details only
  // for the current machine, through `activation`.
  const [remote, setRemote] = useState<{ station: Station; target: Target }>();
  // The place that the list shows. It is the one of the details after those.
  const [last, setLast] = useStored(
    "deploy:place",
    "",
    (v): v is string => typeof v === "string",
  );
  useEffect(() => {
    if (!activation) return;
    setRemote(undefined);
    setLast(placeKey(current.machine, activation.project));
  }, [activation]);
  const detail =
    remote ?? (activation && { station: current, target: activation });

  const [adding, setAdding] = useState(false);
  const [connecting, setConnecting] = useState(false);
  const [listed, setListed] = useState(false);
  // What the last sync suggests, kept while its deployments are reviewed.
  const [suggested, setSuggested] = useState<Suggested[]>();
  const [error, setError] = useState("");
  const [receipt, setReceipt] = useState("");
  const [generation, setGeneration] = useState(0);
  const all = [
    current.machine,
    ...[local, ...known].filter((m) => m.alias !== current.machine.alias),
  ];
  // A library refresh or an edit outside this page invalidates the old plans.
  useEffect(() => {
    const retained = stations.filter((s) =>
      all.some((m) => hostKey(m) === hostKey(s.machine)),
    );
    if (
      stations[0].data !== current.data ||
      retained.length !== stations.length
    ) {
      setStations([current, ...retained.slice(1)]);
      setGeneration((n) => n + 1);
    }
  }, [current.data, known]);
  function store(s: Station) {
    if (s.machine.alias === current.machine.alias) changed(s.data);
    setStations((prev) =>
      prev.some((x) => x.machine.alias === s.machine.alias)
        ? prev.map((x) => (x.machine.alias === s.machine.alias ? s : x))
        : [...prev, s],
    );
  }
  async function run(task: () => Promise<void>) {
    setBusy(true);
    setError("");
    setReceipt("");
    try {
      await task();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }
  function enter(next: Mode) {
    setRemote(undefined);
    setMode(next);
    setAdding(false);
    setConnecting(false);
    setError("");
    setReceipt("");
  }
  const page = (id: keyof typeof pages) => {
    const [name, Icon] = pages[id];
    return (
      <PaneItem
        icon={<Icon />}
        label={name}
        current={mode === id}
        onClick={() => {
          if (mode !== id) enter(id);
        }}
      />
    );
  };
  const messages = (
    <>
      {error && (
        <p role="alert" className={cn(alert, "mt-0 mb-3")}>
          {error}
        </p>
      )}
      {receipt && (
        <p role="status" className={cn(change, "mt-0 mb-3")}>
          {receipt}
        </p>
      )}
    </>
  );
  const add = (label: string, open: () => void) => (
    <button className={primary} aria-haspopup="dialog" onClick={open}>
      <Plus /> {label}
    </button>
  );
  return (
    <fieldset className="min-w-0 border-0 p-0 wrap-anywhere" disabled={busy}>
      {mode !== "Deploy" ? (
        <PageHeader scrolls title={pages[mode][0]} below={messages}>
          {mode === "Git" &&
            listed &&
            add("Connect repository", () => setConnecting(true))}
          {mode === "Permissions" &&
            listed &&
            add("Add rule", () => setAdding(true))}
          {mode === "Machines" && add("Add machine", () => setAdding(true))}
        </PageHeader>
      ) : (
        detail && (
          <PageHeader
            scrolls
            title={nameOf({
              station: detail.station,
              project: detail.target.project,
              key: "",
            })}
            below={messages}
          />
        )
      )}
      {adding && mode !== "Permissions" && (
        <AddMachineDialog
          known={known}
          close={() => setAdding(false)}
          connected={(machine, data) => {
            remember([...known, machine]);
            store({ machine, data });
            setError("");
            setReceipt("");
          }}
        />
      )}
      {mode === "Deploy" && detail && (
        <>
          <button
            className={goBack}
            onClick={() => {
              setRemote(undefined);
              selectAssignment();
            }}
          >
            <ArrowLeft />
            Back to deployments
          </button>
          <Activation
            key={JSON.stringify([
              hostKey(detail.station.machine),
              detail.station.data.catalog.copy_deployments,
              detail.target,
            ])}
            station={detail.station}
            initial={detail.target}
            busy={busy}
            setBusy={setBusy}
            apply={(payload, project, done) =>
              run(async () => {
                const { machine } = detail.station;
                const data = checkSnapshot(
                  await call<Snapshot>(machine, payload),
                );
                store({ machine, data });
                setLast(placeKey(machine, project));
                setRemote(undefined);
                selectAssignment();
                setGeneration((n) => n + 1);
                setReceipt(done);
              })
            }
          />
        </>
      )}
      <div hidden={mode !== "Deploy" || !!detail}>
        <Deployments
          key={generation}
          stations={stations}
          activity={activity}
          all={all}
          initial={initial}
          last={last}
          setLast={setLast}
          manageHarnesses={manageHarnesses}
          addProject={addProject}
          start={start}
          find={find}
          openCollection={openCollection}
          staged={staged}
          reviewed={() => setStaged(undefined)}
          connect={(m) =>
            run(async () => {
              store(await readStation(m));
            })
          }
          open={(station, target) => {
            setError("");
            setReceipt("");
            if (hostKey(station.machine) === hostKey(current.machine)) {
              setRemote(undefined);
              selectAssignment(target);
            } else {
              selectAssignment();
              setRemote({ station, target });
            }
          }}
          setBusy={setBusy}
          changed={store}
          setReceipt={setReceipt}
          active={mode === "Deploy"}
          enter={() => enter("Deploy")}
          messages={mode === "Deploy" && !detail && messages}
          below={
            <>
              <PaneHeading>Harnesses</PaneHeading>
              {page("Config")}
              {page("Permissions")}
              <PaneHeading>Other computers</PaneHeading>
              {page("Machines")}
              {page("Compare")}
              {page("Git")}
            </>
          }
        />
      </div>
      {mode === "Compare" && (
        <Compare
          key={generation}
          machines={all}
          enabled={enabled}
          add={all.length < 2 ? () => setAdding(true) : undefined}
          setBusy={setBusy}
          changed={store}
        />
      )}
      {mode === "Git" && (
        <GitSync
          key={hostKey(current.machine)}
          station={current}
          enabled={enabled}
          connecting={connecting}
          setConnecting={setConnecting}
          setListed={setListed}
          suggested={suggested}
          setSuggested={setSuggested}
          setBusy={setBusy}
          changed={store}
          deploy={(rows) => {
            setStaged(rows);
            setMode("Deploy");
          }}
          configure={() => setMode("Config")}
        />
      )}
      {mode === "Config" && (
        <Config
          key={hostKey(current.machine)}
          station={current}
          setBusy={setBusy}
          changed={store}
          setReceipt={setReceipt}
        />
      )}
      {mode === "Permissions" && (
        <Permissions
          key={hostKey(current.machine)}
          station={current}
          adding={adding}
          setAdding={setAdding}
          setListed={setListed}
          setBusy={setBusy}
          changed={store}
          setReceipt={setReceipt}
        />
      )}
      {mode === "Machines" && (
        <MachineStatus
          all={all}
          stations={stations}
          store={store}
          run={run}
          setReceipt={setReceipt}
          reset={() => setGeneration((n) => n + 1)}
        />
      )}
    </fieldset>
  );
}
