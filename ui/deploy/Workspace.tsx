import { WorkspaceBar } from "../components/WorkspacePanels";
import { useEffect, useState } from "react";
import {
  LayoutGrid,
  ArrowLeftRight,
  Monitor,
  Plus,
  Check,
  ArrowLeft,
} from "lucide-react";
import { AddMachineDialog } from "../app/AddMachineDialog";
import { Activation } from "./Activation";
import { call, checkSnapshot, local, type Machine } from "../lib/hosts";
import type { Snapshot, Target } from "../lib/types";
import { MachineStatus } from "./MachineStatus";
import { Compare } from "./Compare";
import { DeploymentGrid, type Start } from "./DeploymentGrid";
import { label, hostKey, readStation, type Station } from "./stations";
import { connect } from "./styles";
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
  Machines: Monitor,
};
export type Mode = keyof typeof tabs;
type Props = {
  manageHarnesses: () => void;
  addProject: () => void;
  start: Start;
  mode: Mode;
  setMode: (next: Mode) => void;
  activation?: Target;
  selectAssignment: (target?: Target) => void;
  remember: (machines: Machine[]) => void;
  current: Station;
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
  known,
  initial,
  manageHarnesses,
  addProject,
  start,
  busy,
  setBusy,
  changed,
}: Props) {
  const [stations, setStations] = useState([current]);
  // Assignment details on another machine. The library opens details only
  // for the current machine, through `activation`.
  const [remote, setRemote] = useState<{ station: Station; target: Target }>();
  useEffect(() => {
    if (activation) setRemote(undefined);
  }, [activation]);
  const detail =
    remote ?? (activation && { station: current, target: activation });

  const [adding, setAdding] = useState(false);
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
                if (tab === mode && !detail) return;
                setRemote(undefined);
                setMode(tab);
                setAdding(false);
                setError("");
                setReceipt("");
              }}
            >
              <Icon />
              {tab}
            </button>
          );
        })}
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
      {mode === "Compare" && all.length > 1 && (
        <div className="mb-5.5 flex flex-wrap items-center gap-2.25">
          <b className="mr-1.25 text-sm">Machines</b>
          {all.map((m) =>
            stations.some((s) => s.machine.alias === m.alias) ? (
              <span
                key={m.alias}
                className="inline-flex h-8 items-center gap-1.5 rounded-md bg-mint px-2.5 text-sm font-medium text-green [&_svg]:size-3.75"
              >
                <Check />
                {label(m)}
              </span>
            ) : (
              <button
                key={m.alias}
                className={connect}
                onClick={() =>
                  run(async () => {
                    store(await readStation(m));
                  })
                }
              >
                <Plus />
                Connect {label(m)}
              </button>
            ),
          )}
        </div>
      )}
      {adding && (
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
      <div hidden={mode !== "Deploy" || !!detail}>
        <DeploymentGrid
          key={generation}
          stations={stations}
          all={all}
          initial={initial}
          manageHarnesses={manageHarnesses}
          addProject={addProject}
          start={start}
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
          stations={stations}
          add={all.length < 2 ? () => setAdding(true) : undefined}
          setBusy={setBusy}
          changed={store}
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
