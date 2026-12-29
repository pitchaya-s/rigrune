import {
  AlertTriangle,
  ChartNoAxesCombined,
  Compass,
  History,
  LayoutGrid,
  LibraryBig,
  MessagesSquare,
  Search,
  Settings,
} from "lucide-react";
import type { ComponentProps, ReactNode } from "react";
import { RuneMark } from "../components/RuneMark";
import { cn } from "../components/ui";
import { waiting } from "../deploy/updates";
import { shortcut } from "../lib/shortcuts";
import type { Snapshot } from "../lib/types";
import { useHarnesses } from "../settings/preferences";
import type { Area, Open } from "./navigation";
import { notices } from "./scanNotices";

const places: { area: Area; label: string; icon: ReactNode }[] = [
  { area: "library", label: "Library", icon: <LibraryBig /> },
  { area: "discover", label: "Discover", icon: <Compass /> },
  { area: "deploy", label: "Deploy", icon: <LayoutGrid /> },
  { area: "sessions", label: "Sessions", icon: <MessagesSquare /> },
  { area: "usage", label: "Usage", icon: <ChartNoAxesCombined /> },
];

/** An icon with its name below it. */
export function RailButton({
  icon,
  label,
  wrap,
  badge,
  className,
  ...props
}: Omit<ComponentProps<"button">, "children"> & {
  icon: ReactNode;
  label: string;
  /** Let the name take two lines instead of cutting it off. */
  wrap?: boolean;
  /** How many things are waiting there. */
  badge?: number;
}) {
  return (
    <button
      title={label}
      {...props}
      className={cn(
        "relative w-full flex-col gap-1 rounded-lg px-0.5 py-1.75 text-2xs leading-3.25 hover:bg-transparent hover:text-white aria-expanded:text-white aria-[current]:bg-(--rail-open) aria-[current]:text-white short:py-1.25 [&_svg]:size-5 [&_svg]:stroke-[1.6]",
        className,
      )}
    >
      {icon}
      <span
        className={cn("max-w-full text-center", wrap && "whitespace-normal")}
      >
        {label}
      </span>
      {!!badge && (
        <small className="absolute top-1 left-[calc(50%+7px)] min-w-4 rounded-full bg-[#f0c479] px-1 text-center text-[10px] leading-4 font-semibold text-[#3a2503]">
          {badge > 99 ? "99+" : badge}
        </small>
      )}
    </button>
  );
}

/** The strip at the left edge: the areas of the app, and what belongs to all
 * of them. */
export function Rail({
  snapshot,
  area,
  go,
  find,
  open,
  busy,
  machineMenu,
}: {
  snapshot: Snapshot;
  /** The area that is open. */
  area: Area | "settings";
  go: (area: Area) => void;
  find: () => void;
  open: Open;
  busy: boolean;
  machineMenu: ReactNode;
}) {
  const { enabled } = useHarnesses(snapshot.harnesses);
  const updates = waiting(snapshot, enabled).length;
  const warnings = notices(snapshot.inventory.warnings, snapshot.home);
  const pending = !!snapshot.history?.pending;
  return (
    <div
      inert={busy}
      className="rail flex w-18 shrink-0 flex-col gap-0.5 overflow-y-auto px-1.5 pb-2.5 [scrollbar-width:none]"
    >
      <div className="grid h-15 shrink-0 place-items-center text-white">
        <RuneMark className="size-6.5 text-inherit" />
      </div>
      <nav aria-label="Main navigation" className="flex flex-col gap-0.5">
        {places.map((place) => {
          const badge = place.area === "deploy" ? updates : 0;
          return (
            <RailButton
              key={place.area}
              icon={place.icon}
              label={place.label}
              badge={badge}
              aria-current={area === place.area ? "page" : undefined}
              aria-label={place.label}
              title={
                !badge
                  ? undefined
                  : badge === 1
                    ? "1 deployment has an update"
                    : badge + " deployments have updates"
              }
              onClick={() => go(place.area)}
            />
          );
        })}
      </nav>
      <div className="mt-auto flex flex-col gap-0.5 pt-2">
        {warnings.length > 0 && (
          <RailButton
            icon={<AlertTriangle />}
            label="Notices"
            badge={warnings.length}
            aria-label="Scan notices"
            title="What the last scan couldn't read"
            onClick={() => open("issues")}
          />
        )}
        <RailButton
          icon={<Search />}
          label="Go to…"
          title={`Go to a page, collection or resource (${shortcut("K")})`}
          onClick={find}
        />
        <RailButton
          icon={pending ? <AlertTriangle /> : <History />}
          label="History"
          aria-label={pending ? "History, interrupted operation" : "History"}
          title={
            pending
              ? "An operation was interrupted. Review recovery"
              : "What RigRune changed, and how to undo it"
          }
          className={pending ? "text-[#f0c479]" : undefined}
          onClick={() => open("history")}
        />
        {machineMenu}
        <RailButton
          icon={<Settings />}
          label="Settings"
          aria-current={area === "settings" ? "page" : undefined}
          title={`Settings (${shortcut(",")})`}
          onClick={() => open("settings")}
        />
      </div>
    </div>
  );
}
