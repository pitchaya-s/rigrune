import { WorkspaceBar } from "../components/WorkspacePanels";
import { useEffect, useState } from "react";
import {
  LayoutGrid,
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
import type { Snapshot, Target } from "../lib/types";
import { useHarnesses } from "../settings/preferences";
import { MachineStatus } from "./MachineStatus";
import { Compare } from "./Compare";
import { Config } from "./Config";
import { GitSync } from "./GitSync";
import type { Suggested } from "./git";
import { Permissions } from "./Permissions";
import { DeploymentGrid, type Start } from "./DeploymentGrid";
import { Suggestions } from "./Suggestions";
import { hostKey, readStation, type Row, type Station } from "./stations";
import {
  alert,
  change,
  cn,
  goBack,
  primary,
  tab as tabButton,
} from "../components/ui";

const tabs = {
  Deploy: LayoutGrid,
  Compare: ArrowLeftRight,
  Git: GitBranch,
  Config: SlidersHorizontal,
  Permissions: ShieldBan,
  Machines: Monitor,
};
export type Mode = keyof typeof tabs;
type Props = {
  manageHarnesses: () => void;
  addProject: () => void;
  start: Start;
  /** Searches Discover. */
  find: (query: string) => void;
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
  useEffect(() => {
    if (activation) setRemote(undefined);
  }, [activation]);
  const detail =
    remote ?? (activation && { station: current, target: activation });

  const [adding, setAdding] = useState(false);
  const [connecting, setConnecting] = useState(false);
  const [listed, setListed] = useState(false);
  // What the last sync suggests, kept while its deployments are reviewed.
  const [suggested, setSuggested] = useState<Suggested[]>();
  const [suggesting, setSuggesting] = useState(false);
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
  return (
    <fieldset
      className="mx-auto my-0 max-w-[1580px] min-w-0 border-0 p-0 wrap-anywhere"
      disabled={busy}
    >
      <WorkspaceBar title="Deploy &amp; sync">
        {(Object.keys(tabs) as Mode[]).map((tab) => {
          const Icon = tabs[tab];
          return (
            <button
              key={tab}
              className={tabButton}
              aria-pressed={mode === tab}
              onClick={() => {
                if (tab === mode && !detail && !suggesting) return;
                setRemote(undefined);
                setSuggesting(false);
                setMode(tab);
                setAdding(false);
                setConnecting(false);
                setError("");
                setReceipt("");
              }}
            >
              <Icon />
              {tab}
            </button>
          );
        })}
        {mode === "Git" && listed && (
          <button
            className={cn(primary, "ml-auto")}
            aria-haspopup="dialog"
            onClick={() => setConnecting(true)}
          >
            <Plus /> Connect repository
          </button>
        )}
        {mode === "Permissions" && listed && (
          <button
            className={cn(primary, "ml-auto")}
            aria-haspopup="dialog"
            onClick={() => setAdding(true)}
          >
            <Plus /> Add rule
          </button>
        )}
        {mode === "Machines" && (
          <button
            className={cn(primary, "ml-auto")}
            aria-haspopup="dialog"
            onClick={() => setAdding(true)}
          >
            <Plus /> Add machine
          </button>
        )}
      </WorkspaceBar>
      {error && (
        <p role="alert" className={alert}>
          {error}
        </p>
      )}
      {receipt && (
        <p role="status" className={change}>
          {receipt}
        </p>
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
            apply={(payload, done) =>
              run(async () => {
                const { machine } = detail.station;
                const data = checkSnapshot(
                  await call<Snapshot>(machine, payload),
                );
                store({ machine, data });
                setRemote(undefined);
                selectAssignment();
                setGeneration((n) => n + 1);
                setReceipt(done);
              })
            }
          />
        </>
      )}
      {mode === "Deploy" && !detail && suggesting && (
        <>
          <button
            className={goBack}
            onClick={() => {
              setSuggesting(false);
              setReceipt("");
            }}
          >
            <ArrowLeft />
            Back to deployments
          </button>
          <Suggestions
            key={hostKey(current.machine)}
            station={current}
            addProject={addProject}
            find={find}
            setBusy={setBusy}
            changed={store}
            setReceipt={setReceipt}
          />
        </>
      )}
      <div hidden={mode !== "Deploy" || !!detail || suggesting}>
        <DeploymentGrid
          key={generation}
          stations={stations}
          activity={activity}
          all={all}
          initial={initial}
          manageHarnesses={manageHarnesses}
          addProject={addProject}
          start={start}
          suggest={() => {
            setError("");
            setReceipt("");
            setSuggesting(true);
          }}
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
