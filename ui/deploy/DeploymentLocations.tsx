import { Check, Monitor, Plus, Server } from "lucide-react";
import { short } from "../app/navigation";
import { cn } from "../components/ui";
import { type Machine } from "../lib/hosts";
import { isStrings, useStored } from "../lib/stored";
import { hostKey, label, type Station } from "./stations";
import {
  addMachine,
  connect as connectButton,
  tone as toneClass,
} from "./styles";

// A place is one machine's Home or one of its projects.
export type Place = { station: Station; project: string | null; key: string };
const placeKey = (m: Machine, project: string | null) =>
  JSON.stringify([hostKey(m), project]);
export const where = (p: Place) =>
  p.project ? short(p.project, p.station.data.home) : "Home";
export const describe = (p: Place) =>
  label(p.station.machine) + " · " + where(p);
function MachineChip({ machine, tone }: { machine: Machine; tone: number }) {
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

export function useDeploymentLocations(stations: Station[], all: Machine[]) {
  const [chosen, setChosen] = useStored("deploy:where", [], isStrings);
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

  const connected = new Set(stations.map((s) => hostKey(s.machine)));
  return { tone, places, shown, inView, multi, show, connected };
}
export type Locations = ReturnType<typeof useDeploymentLocations>;
export function DeploymentLocations({
  stations,
  all,
  locations,
  enabled,
  connect,
  onAddMachine,
}: {
  stations: Station[];
  all: Machine[];
  locations: Locations;
  enabled: (name: string) => boolean;
  connect: (machine: Machine) => void;
  onAddMachine: () => void;
}) {
  const { tone, places, shown, inView, show, connected } = locations;
  return (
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
  );
}
