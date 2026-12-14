import { useEffect, useState } from "react";
import {
  LayoutGrid,
  ArrowLeftRight,
  Monitor,
  Plus,
  Check,
  ArrowLeft,
  Server,
} from "lucide-react";
import { Activation } from "./Activation";
import { call, checkSnapshot, local, type Machine } from "../lib/hosts";
import type { Snapshot, Target } from "../lib/types";
import { MachineStatus } from "./MachineStatus";
import { Compare } from "./Compare";
import { DeploymentGrid } from "./DeploymentGrid";
import { label, hostKey, readStation, type Station } from "./stations";
import { addMachine, connect } from "./styles";
import {
  alert,
  change,
  goBack,
  primary,
  tab as tabButton,
  tabs as tabBar,
} from "../components/ui";

const tabs = {
  Deploy: LayoutGrid,
  Compare: ArrowLeftRight,
  Machines: Monitor,
};
export type Mode = keyof typeof tabs;
type Props = {
  manageHarnesses: () => void;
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
  const [alias, setAlias] = useState("");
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
      <div className={tabBar}>
        <h1 className="mr-auto">Deploy &amp; sync</h1>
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
      </div>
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
      {mode === "Compare" && (
        <div className="mb-5.5 flex flex-wrap items-center gap-2.25">
          <b className="mr-1.25 text-sm">Machines</b>
          {all.map((m) =>
            stations.some((s) => s.machine.alias === m.alias) ? (
              <span
                key={m.alias}
                className="inline-flex h-8 items-center gap-1.5 rounded-md bg-mint px-2.5 text-sm font-[570] text-green [&_svg]:size-3.75"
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
          <button
            className={addMachine}
            aria-expanded={adding}
            onClick={() => setAdding(!adding)}
          >
            <Server />
            Add machine
          </button>
        </div>
      )}
      {adding && (mode === "Deploy" || mode === "Compare") && !detail && (
        <form
          className="mb-4 flex items-end gap-3 rounded-xl bg-bg p-4"
          onSubmit={(e) => {
            e.preventDefault();
            void run(async () => {
              const name = alias.trim();
              if (all.some((m) => m.alias === name))
                throw Error("This machine is already listed.");
              const data = checkSnapshot(
                await call<Snapshot>({ alias: name }, { action: "scan" }),
              );
              if (!data.identity)
                throw Error("Missing remote installation identity.");
              const machine = { alias: name, identity: data.identity };
              remember([...known, machine]);
              store({ machine, data });
              setAlias("");
              setAdding(false);
            });
          }}
        >
          <label className="m-0 block font-[550]">
            Trusted SSH alias
            <input
              className="mt-1.5"
              value={alias}
              required
              placeholder="build-server"
              onChange={(e) => setAlias(e.target.value)}
            />
          </label>
          <button disabled={!alias.trim()} className={primary}>
            Connect
          </button>
          <button type="button" onClick={() => setAdding(false)}>
            Cancel
          </button>
        </form>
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
              detail.target,
            ])}
            snapshot={detail.station.data}
            machine={detail.station.machine}
            initial={detail.target}
            busy={busy}
            setBusy={setBusy}
            apply={(payload) =>
              run(async () => {
                const { machine } = detail.station;
                const data = checkSnapshot(
                  await call<Snapshot>(machine, payload),
                );
                store({ machine, data });
                setRemote(undefined);
                selectAssignment();
                setGeneration((n) => n + 1);
                setReceipt(
                  "Updated " +
                    detail.target.group +
                    " on " +
                    label(machine) +
                    ".",
                );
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
          adding={adding}
          toggleAdd={() => setAdding(!adding)}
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
        />
      </div>
      {mode === "Compare" && (
        <Compare
          key={generation}
          stations={stations}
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
