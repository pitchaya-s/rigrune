import {
  Folder,
  FolderX,
  House,
  Monitor,
  Plus,
  Server,
  type LucideIcon,
} from "lucide-react";
import { useState } from "react";
import { short } from "../app/navigation";
import { cn, eyebrow } from "../components/ui";
import { leafOf } from "../lib/collections";
import { inSentence, type Machine } from "../lib/hosts";
import {
  missing,
  placeKey,
  type Locations,
  type Place,
} from "./DeploymentLocations";
import { hostKey, label, type Row, type Station } from "./stations";
import { connect as connectButton, tone as toneClass } from "./styles";

export const nameOf = ({ project }: Place) =>
  project ? leafOf(project) : "Home";

/** Projects that people opened in a harness, and didn't add here yet. */
export const foundOn = (station: Station): Place[] =>
  (station.data.suggestedProjects ?? []).map((project) => ({
    station,
    project,
    key: placeKey(station.machine, project),
  }));

/** How many found projects show before the others. */
const few = 6;

/** Home and the projects of each machine, one of them open. */
export function Places({
  stations,
  all,
  locations,
  open,
  show,
  staged,
  enabled,
  connect,
  addProject,
}: {
  stations: Station[];
  all: Machine[];
  locations: Locations;
  open: Place;
  show: (key: string) => void;
  staged: Row[];
  enabled: (harness: string) => boolean;
  connect: (machine: Machine) => void;
  addProject: () => void;
}) {
  const [every, setEvery] = useState(false);
  const { places, connected, tone } = locations;
  const known = [...places, ...stations.flatMap(foundOn)];
  function row(p: Place) {
    const { data } = p.station;
    const deployed = new Set(
      data.assignments
        .filter(
          (a) => a.target.project === p.project && enabled(a.target.harness),
        )
        .map((a) => a.target.group),
    ).size;
    const changes = staged.filter(
      (r) =>
        r.target.project === p.project &&
        hostKey(r.station.machine) === hostKey(p.station.machine),
    ).length;
    const Icon: LucideIcon = missing(p) ? FolderX : p.project ? Folder : House;
    const twin = known.some(
      (o) =>
        o.station === p.station && o.key !== p.key && nameOf(o) === nameOf(p),
    );
    return (
      <button
        key={p.key}
        className={cn(
          "min-h-8.5 w-full justify-start gap-2.25 @max-[760px]:w-auto rounded-lg px-2.5 py-1 text-left font-medium",
          p.key === open.key && "bg-pale text-purple hover:bg-pale",
        )}
        aria-current={p.key === open.key}
        title={
          missing(p)
            ? p.project + " is no longer there"
            : (p.project ?? "Loads in every project")
        }
        onClick={() => show(p.key)}
      >
        <Icon
          className={cn(
            "size-4 flex-none text-muted",
            missing(p) && "text-warn",
            p.key === open.key && "text-purple",
          )}
        />
        <span className="min-w-0 flex-1 truncate">
          {twin && p.project ? short(p.project, data.home) : nameOf(p)}
        </span>
        {changes > 0 ? (
          <small className="flex-none text-xs font-normal text-purple">
            {changes} staged
          </small>
        ) : (
          deployed > 0 && (
            <small
              className="flex-none text-xs font-normal text-muted tabular-nums"
              title={
                deployed === 1
                  ? "1 collection deployed"
                  : deployed + " collections deployed"
              }
            >
              {deployed}
            </small>
          )
        )}
      </button>
    );
  }
  const others = all.filter((m) => !connected.has(hostKey(m)));
  return (
    <nav
      aria-label="Places"
      className="sticky top-19 max-h-[calc(100vh-110px)] min-w-0 space-y-4 overflow-y-auto pb-2 @max-[760px]:static @max-[760px]:max-h-none @max-[760px]:space-y-2"
    >
      {stations.map((station) => {
        const found = foundOn(station);
        const { machine } = station;
        // The open one stays in sight.
        const shown = found.filter(
          (p, i) => every || i < few || p.key === open.key,
        );
        return (
          <div
            key={hostKey(machine)}
            className="space-y-0.5 @max-[760px]:flex @max-[760px]:flex-wrap @max-[760px]:items-center @max-[760px]:gap-1 @max-[760px]:space-y-0"
          >
            {(stations.length > 1 || others.length > 0) && (
              <h3
                className={cn(
                  "mt-0 mb-1.5 flex items-center gap-1.75 px-2.5 text-sm font-medium tracking-normal text-ink normal-case [&_svg]:size-3.75 [&_svg]:text-(--tone)",
                  toneClass(tone(machine)),
                )}
              >
                {machine.alias ? <Server /> : <Monitor />}
                {label(machine)}
              </h3>
            )}
            {places
              .filter((p) => p.station === station)
              .map((p) => (
                <div key={p.key}>{row(p)}</div>
              ))}
            {found.length > 0 && (
              <>
                <h4 className={cn(eyebrow, "mt-3.5 mb-1 px-2.5")}>
                  Found on {inSentence(machine.alias)}
                </h4>
                {shown.map(row)}
                {shown.length < found.length && (
                  <button
                    className="min-h-8 w-full justify-start px-2.5 text-xs text-muted"
                    onClick={() => setEvery(true)}
                  >
                    Show {found.length - shown.length} more
                  </button>
                )}
              </>
            )}
          </div>
        );
      })}
      <div className="flex flex-col items-start gap-1.5">
        {others.map((m) => (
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
          className="min-h-8 px-2.5 text-sm text-muted"
          onClick={addProject}
        >
          <Plus />
          Add project
        </button>
      </div>
    </nav>
  );
}
