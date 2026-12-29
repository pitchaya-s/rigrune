import { FolderX, Monitor, Plus, Server } from "lucide-react";
import { short } from "../app/navigation";
import { cn, seg, segButton } from "../components/ui";
import { type Machine } from "../lib/hosts";
import { isStrings, useStored } from "../lib/stored";
import { hostKey, label, type Row, type Station } from "./stations";
import { connect as connectButton, tone as toneClass } from "./styles";

// A place is one machine's Home or one of its projects.
export type Place = { station: Station; project: string | null; key: string };
export const placeKey = (m: Machine, project: string | null) =>
  JSON.stringify([hostKey(m), project]);
export const missing = ({ project, station }: Place) =>
  !!project && !!station.data.missingProjects?.includes(project);
export const where = (p: Place) =>
  p.project ? short(p.project, p.station.data.home) : "Home";
export const describe = (p: Place) =>
  label(p.station.machine) + " · " + where(p);
function MachineChip({ machine, tone }: { machine: Machine; tone: number }) {
  return (
    <span
      className={cn(
        "inline-flex flex-none items-center gap-1.5 px-2 text-xs font-semibold whitespace-nowrap text-ink [&_svg]:size-3.5 [&_svg]:text-(--tone)",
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
  // Until someone chooses, whatever has a deployment.
  const used = places.filter((p) =>
    p.station.data.assignments.some((a) => a.target.project === p.project),
  );
  const shown = [picked, used, places.slice(0, 1)].find((p) => p.length)!;
  const inView = new Set(shown.map((p) => p.key));
  const multi = shown.length > 1;
  function show(keys: string[], visible: boolean) {
    const next = new Set([...chosen, ...inView]);
    for (const key of keys) visible ? next.add(key) : next.delete(key);
    if (places.some((p) => next.has(p.key))) setChosen([...next]);
  }
  /** Brings the places of deployments chosen elsewhere into view. */
  function reveal(rows: Row[]) {
    const keys = rows.map((r) => placeKey(r.station.machine, r.target.project));
    setChosen([...new Set([...chosen, ...keys])]);
  }

  const connected = new Set(stations.map((s) => hostKey(s.machine)));
  return { tone, places, shown, inView, multi, show, reveal, connected };
}
export type Locations = ReturnType<typeof useDeploymentLocations>;
export function DeploymentLocations({
  stations,
  all,
  locations,
  enabled,
  connect,
  addProject,
}: {
  stations: Station[];
  all: Machine[];
  locations: Locations;
  enabled: (name: string) => boolean;
  connect: (machine: Machine) => void;
  addProject: () => void;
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
          className={cn(seg, "flex-wrap", toneClass(tone(s.machine)))}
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
                  className={cn(
                    segButton,
                    "gap-1.5 px-2.5 disabled:opacity-100 [&_small]:text-2xs [&_small]:text-muted [&_small]:tabular-nums",
                  )}
                  aria-pressed={visible}
                  aria-label={describe(p)}
                  disabled={visible && shown.length === 1}
                  title={
                    missing(p)
                      ? p.project + " is no longer there"
                      : visible && shown.length === 1
                        ? "At least one location stays in view"
                        : (visible ? "Hide " : "Show ") +
                          (p.project ?? "Home") +
                          " · " +
                          n +
                          " deployed"
                  }
                  onClick={() => show([p.key], !visible)}
                >
                  {missing(p) && <FolderX className="size-3.5 text-warn" />}
                  {p.project ? p.project.split("/").at(-1) : "Home"}
                  {n > 0 && <small>{n}</small>}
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
      <button className="min-h-8 px-2 text-sm text-muted" onClick={addProject}>
        <Plus />
        Add project
      </button>
    </div>
  );
}
