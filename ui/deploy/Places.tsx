import {
  ChevronDown,
  Folder,
  FolderX,
  House,
  Monitor,
  Plug,
  Plus,
  Server,
  type LucideIcon,
} from "lucide-react";
import { useState } from "react";
import { short } from "../app/navigation";
import { PaneHeading, PaneItem } from "../components/Pane";
import { cn, headerButton } from "../components/ui";
import { leafOf } from "../lib/collections";
import { inSentence, type Machine } from "../lib/hosts";
import {
  missing,
  placeKey,
  type Locations,
  type Place,
} from "./DeploymentLocations";
import { hostKey, label, type Row, type Station } from "./stations";
import { tone as toneClass } from "./styles";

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

/** Home and the projects of each machine, in the sidebar. */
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
  /** The key of the place that the page is about, if it is about one. */
  open?: string;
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
      <PaneItem
        key={p.key}
        icon={<Icon className={cn(missing(p) && "text-warn!")} />}
        label={twin && p.project ? short(p.project, data.home) : nameOf(p)}
        title={
          missing(p)
            ? p.project + " is no longer there"
            : (p.project ?? "Loads in every project")
        }
        count={
          changes > 0 ? (
            <span className="text-purple">{changes} staged</span>
          ) : (
            deployed > 0 && (
              <span
                title={
                  deployed === 1
                    ? "1 collection deployed"
                    : deployed + " collections deployed"
                }
              >
                {deployed}
              </span>
            )
          )
        }
        current={p.key === open}
        onClick={() => show(p.key)}
      />
    );
  }
  const others = all.filter((m) => !connected.has(hostKey(m)));
  const several = stations.length > 1 || others.length > 0;
  return (
    <>
      {stations.map((station, i) => {
        const found = foundOn(station);
        const { machine } = station;
        // The open one stays in sight.
        const shown = found.filter(
          (p, i) => every || i < few || p.key === open,
        );
        return (
          <section
            key={hostKey(machine)}
            aria-label={several ? label(machine) : "Places"}
          >
            <PaneHeading
              action={
                // Settings lists the projects of the current machine.
                i === 0 && (
                  <button
                    className={headerButton}
                    title="Add project"
                    aria-label="Add project"
                    onClick={addProject}
                  >
                    <Plus />
                  </button>
                )
              }
            >
              {several ? (
                <span
                  className={cn(
                    "flex items-center gap-1.75 [&_svg]:size-3.5 [&_svg]:text-(--tone)",
                    toneClass(tone(machine)),
                  )}
                >
                  {machine.alias ? <Server /> : <Monitor />}
                  <span className="truncate">{label(machine)}</span>
                </span>
              ) : (
                "Places"
              )}
            </PaneHeading>
            {places.filter((p) => p.station === station).map(row)}
            {found.length > 0 && (
              <>
                <PaneHeading>Found on {inSentence(machine.alias)}</PaneHeading>
                {shown.map(row)}
                {shown.length < found.length && (
                  <PaneItem
                    icon={<ChevronDown />}
                    label={`Show ${found.length - shown.length} more`}
                    current={false}
                    className="text-muted"
                    onClick={() => setEvery(true)}
                  />
                )}
              </>
            )}
          </section>
        );
      })}
      {others.map((m) => (
        <PaneItem
          key={hostKey(m)}
          icon={<Plug />}
          label={"Connect " + label(m)}
          title={"Show what is deployed on " + label(m)}
          current={false}
          className="text-muted first:mt-2"
          onClick={() => connect(m)}
        />
      ))}
    </>
  );
}
