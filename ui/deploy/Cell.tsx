import {
  Check,
  CornerDownRight,
  Minus,
  Plus,
  RefreshCw,
  type LucideIcon,
} from "lucide-react";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import { cn } from "../components/ui";
import { describe, type Place } from "./DeploymentLocations";
import { adoptable } from "./destinations";
import { marks, type Look, type Mark } from "./looks";
import { staging } from "./StagedChanges";
import type { Row } from "./stations";
import { membership } from "./updates";

const cellButton =
  "group relative h-8 min-h-8 w-full gap-1.25 border border-transparent px-2 py-0 text-xs whitespace-nowrap [scroll-margin-block:56px_96px] [&_svg]:size-3.5";
const cellStates: Record<string, string> = {
  Off: "bg-transparent text-muted hover:bg-bg focus-visible:bg-bg",
  Enabled: "bg-transparent hover:bg-bg",
  Changed: "bg-transparent hover:bg-bg",
};
// Each cell is a socket on a patch bay: hollow when off, lit when the
// collection is wired to that harness, amber when an update is waiting.
const socket =
  "inline-grid size-4.5 flex-none place-items-center rounded-full [&>svg]:size-2.75! [&>svg]:stroke-[3]";
const sockets: Record<string, string> = {
  Off: "border border-[color-mix(in_srgb,var(--line),var(--muted)_45%)] text-muted [&>svg]:opacity-0 group-hover:[&>svg]:opacity-100 group-focus-visible:[&>svg]:opacity-100 group-hover:border-purple group-hover:text-purple",
  Enabled: "bg-accent text-white",
  Changed: "bg-warn text-surface",
  // Off, with its skills already provided: half lit.
  Partial:
    "border border-[color-mix(in_srgb,var(--line),var(--muted)_45%)] bg-[linear-gradient(90deg,color-mix(in_srgb,var(--muted)_45%,transparent)_50%,transparent_50%)] text-muted [&>svg]:opacity-0 group-hover:[&>svg]:opacity-100 group-focus-visible:[&>svg]:opacity-100 group-hover:border-purple group-hover:bg-none group-hover:text-purple",
};
function Socket({ state }: { state: keyof typeof sockets }) {
  return (
    <span className={cn(socket, sockets[state])}>
      {state === "Enabled" ? (
        <Check />
      ) : state === "Changed" ? (
        <RefreshCw />
      ) : (
        <Plus />
      )}
    </span>
  );
}
const names = { Off: "Off", Enabled: "On", Changed: "Update available" };
const stagedOn =
  "border-[1.5px] border-dashed border-purple bg-pale text-purple";
const stagedOff =
  "border-[1.5px] border-dashed border-danger bg-removed-bg text-danger";
const stagedIcons: Record<Row["action"], LucideIcon> = {
  enable: Plus,
  disable: Minus,
  refresh: RefreshCw,
};
const viaCell =
  "relative box-border flex h-8 w-0 min-w-full items-center justify-center gap-1.25 rounded-md px-1.5 text-xs whitespace-nowrap text-muted [scroll-margin-block:56px_96px] [&_span]:min-w-0 [&_span]:overflow-hidden [&_span]:text-ellipsis [&_svg]:size-3.25";

/** What selecting a cell stages, if it does anything. */
export function stages(p: Place, look: Look): Row | undefined {
  const { station } = p;
  const { data } = station;
  const { target, active, pending, mark, gone } = look;
  if (mark === "Provided" || (gone && !active)) return;
  // Nothing to install, but RigRune can take over what is in the harness's
  // own folder and settings.
  if (mark === "There")
    return adoptable(data, target, [])
      ? { station, target, action: "enable", adopt: true, exclude: [] }
      : undefined;
  return {
    station,
    target,
    action: active ? (pending ? "refresh" : "disable") : "enable",
    adopt: false,
    exclude: membership(data.memberships, target.group, active).excluded,
  };
}

/** A collection in one harness of one place. The parent listens for clicks
 * on `data-key`. */
export function Cell({
  place,
  look,
  compact,
}: {
  place: Place;
  look: Look;
  /** Only as wide as its socket. */
  compact?: boolean;
}) {
  const { target, key, active, gone, pending, staged, covered, via, mark } =
    look;
  const { group, harness } = target;
  const state = pending ? "Changed" : active ? "Enabled" : "Off";
  const name = [group, describe(place), harness];
  // Cursor can't be told to skip Claude Code's or Codex's folder.
  const fixed =
    harness === "Cursor" &&
    covered.via.some((n) => n === "Claude Code" || n === "Codex")
      ? " Cursor reads their skills, and RigRune can't turn that off."
      : "";
  // Harnesses show as logos, which keeps the column narrow.
  const source = covered.harnesses ? (
    <span className="inline-flex items-center gap-0.5">
      {covered.via.map((n) => (
        <HarnessLogo key={n} name={n} className="size-3.5" />
      ))}
    </span>
  ) : (
    <span>{via}</span>
  );
  if (mark === "Provided")
    return (
      <span
        className={cn(viaCell, compact && "px-0")}
        role="img"
        data-key={key}
        aria-label={[...name, "Provided by " + via].join(" · ")}
        title={"Provided by " + via + "." + (fixed || " Change it there.")}
      >
        <CornerDownRight />
        {!compact && source}
      </span>
    );
  if (mark === "There") {
    const manage = !!stages(place, look);
    const Cell = manage ? "button" : "span";
    return (
      <Cell
        className={cn(viaCell, manage && "bg-transparent hover:bg-bg")}
        role={manage ? undefined : "img"}
        data-key={key}
        aria-label={[...name, "Already there"].join(" · ")}
        title={
          `${harness} already reads everything in ${group} from where it is. ` +
          (manage
            ? "Select to manage it with this collection"
            : "There is nothing to deploy")
        }
      >
        <Check />
      </Cell>
    );
  }
  const status = staged ? staging[staged] : names[state];
  const tone = staged === "disable" ? stagedOff : stagedOn;
  const Icon = staged && stagedIcons[staged];
  return (
    <button
      className={cn(
        cellButton,
        staged ? !compact && tone : cellStates[state],
        compact && "px-0",
      )}
      data-key={key}
      aria-pressed={!!staged}
      aria-label={[
        ...name,
        status,
        ...(via ? ["Skills provided by " + via] : []),
      ].join(" · ")}
      title={
        staged
          ? "Staged. Select again to undo"
          : active
            ? pending
              ? `Update available: ${pending}. Select to update`
              : gone
                ? "The project folder is no longer there. Select to remove"
                : "On. Select to remove"
            : via
              ? "Its skills are provided by " +
                via +
                ". Select to deploy the rest." +
                fixed
              : "Off. Select to deploy"
      }
    >
      {Icon && compact && (
        <span className={cn(socket, "size-5", tone)}>
          <Icon />
        </span>
      )}
      {!compact && staged === "enable" && (
        <>
          <Plus />
          On
        </>
      )}
      {!compact && staged === "disable" && <s>Off</s>}
      {!compact && staged === "refresh" && (
        <>
          <RefreshCw />
          Update
        </>
      )}
      {!staged && <Socket state={via && state === "Off" ? "Partial" : state} />}
      {via && !compact && (
        <span className="inline-flex items-center gap-0.5 [&>svg]:size-3.25!">
          <CornerDownRight />
          {source}
        </span>
      )}
    </button>
  );
}

export function MarkIcon({ mark }: { mark: Mark }) {
  if (mark === "Provided") return <CornerDownRight className="size-3.5" />;
  if (mark === "There") return <Check className="size-3.5" />;
  if (mark === "Staged")
    return <i className={cn("h-3.5 w-5 rounded-sm", stagedOn)} />;
  return <Socket state={mark} />;
}
export function GridLegend({ seen }: { seen: Set<Mark> }) {
  return (
    <div
      className="legend mx-0.5 mt-2.5 mb-0 flex flex-wrap gap-x-4.5 gap-y-1.5 text-xs text-muted [&>span]:inline-flex [&>span]:items-center [&>span]:gap-1.75"
      aria-hidden="true"
    >
      {(Object.keys(marks) as Mark[])
        .filter((mark) => seen.has(mark))
        .map((mark) => (
          <span key={mark}>
            <MarkIcon mark={mark} />
            {marks[mark]}
          </span>
        ))}
    </div>
  );
}
