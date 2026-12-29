import { Folder, FolderX, House } from "lucide-react";
import { short } from "../app/navigation";
import { FilterMenu } from "../components/FilterMenu";
import { cn } from "../components/ui";
import { leafOf } from "../lib/collections";
import { inSentence, type Machine } from "../lib/hosts";
import { isStrings, useStored } from "../lib/stored";
import { hostKey, label, type Row, type Station } from "./stations";
import { tone as toneClass } from "./styles";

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
  return {
    tone,
    places,
    shown,
    inView,
    /** Whether someone chose them. */
    picked: picked.length > 0,
    multi,
    show,
    reveal,
    connected,
  };
}
export type Locations = ReturnType<typeof useDeploymentLocations>;
/** Which places the grid shows side by side. */
export function PlaceFilter({ locations }: { locations: Locations }) {
  const { tone, places, shown, inView, picked, show, connected } = locations;
  if (places.length < 2) return null;
  const name = ({ project, station }: Place) =>
    (project ? leafOf(project) : "Home") +
    (connected.size > 1 ? " on " + inSentence(station.machine.alias) : "");
  return (
    <FilterMenu
      label="Places in view"
      value=""
      selected={[...inView]}
      on={picked}
      caption={
        !picked
          ? "Place"
          : shown.length === 1
            ? name(shown[0])
            : `Place: ${shown.length}`
      }
      options={places.map((p) => {
        const Icon = missing(p) ? FolderX : p.project ? Folder : House;
        return {
          value: p.key,
          label: name(p),
          icon: (
            <Icon
              className={cn(
                "size-4 text-(--tone)",
                toneClass(tone(p.station.machine)),
              )}
            />
          ),
        };
      })}
      onChange={(key) => show([key], !inView.has(key))}
    />
  );
}
