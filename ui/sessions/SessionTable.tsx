import { ChevronRight } from "lucide-react";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import { gridHeader, gridRow } from "../components/ResourceGrid";
import { cn } from "../components/ui";
import { useTableColumns } from "../components/useTableColumns";
import { ago } from "../library/activity";
import { useNow } from "../lib/now";
import { when } from "../lib/when";
import { usePreferences } from "../settings/preferences";
import { Marked } from "./Marked";
import { folderOf, keyOf, type Session } from "./search";

export function SessionTable({
  sessions,
  words,
  current,
  open,
}: {
  sessions: Session[];
  words: string[];
  current?: string;
  open: (session: Session) => void;
}) {
  const {
    compact: [compact],
  } = usePreferences();
  const now = useNow();
  const { header, widths, remaining, divider, resetButton } = useTableColumns(
    "sessions:column-widths",
    [180, 80, 32],
    (width, gap) => {
      const space = width - 28 - 3 * gap;
      const project = Math.min(170, Math.round(space * 0.2));
      const rest = space > 640 ? 240 : 130;
      return { space, defaults: [space - project - rest, project] };
    },
  );
  // The date is the first to go when the list gets narrow.
  const dated = remaining >= 210;
  const grid = {
    gridTemplateColumns: `${widths[0]}px ${widths[1]}px minmax(0,1fr) ${dated ? "92px " : ""}28px`,
  };
  const column = (label: string, resize?: 0 | 1) => (
    <div
      role="columnheader"
      className="relative flex min-w-0 items-center self-stretch"
    >
      {label}
      {resize !== undefined && divider(resize, label)}
    </div>
  );
  return (
    <div role="table" aria-label="Sessions">
      <div role="row" ref={header} style={grid} className={gridHeader}>
        {column("Session", 0)}
        {column("Project", 1)}
        {column("Harness")}
        {dated && column("Last message")}
        <div role="columnheader" className="grid">
          <span className="sr-only">Details</span>
          {resetButton}
        </div>
      </div>
      {sessions.map((session) => {
        const selected = current === keyOf(session);
        return (
          <div
            key={keyOf(session)}
            role="row"
            aria-selected={selected}
            style={grid}
            className={gridRow(compact, selected)}
            onClick={() => open(session)}
          >
            <div role="cell" className="min-w-0 py-1.5">
              <button
                className="block max-w-full justify-start truncate p-0 text-left font-medium text-ink hover:bg-transparent hover:text-purple"
                title={session.title}
              >
                <Marked text={session.title} words={words} />
              </button>
              {session.excerpt && (
                <span className="mt-0.5 line-clamp-2 text-xs leading-normal wrap-anywhere text-muted">
                  <Marked text={session.excerpt} words={words} />
                </span>
              )}
            </div>
            <div role="cell" className="truncate" title={session.cwd}>
              {folderOf(session.cwd)}
            </div>
            <div role="cell" className="flex min-w-0 items-center gap-2">
              <span title={session.harness}>
                <HarnessLogo name={session.harness} />
              </span>
              <span className={remaining < 90 ? "sr-only" : "truncate"}>
                {session.harness}
              </span>
            </div>
            {dated && (
              <div
                role="cell"
                className="truncate text-xs text-muted tabular-nums"
                title={when(Date.parse(session.updated) / 1000, now)}
              >
                {ago(session.updated, now)}
              </div>
            )}
            <div role="cell" className="grid">
              <ChevronRight
                aria-hidden
                className={cn(
                  "justify-self-center text-muted",
                  !selected &&
                    "opacity-0 group-focus-within:opacity-100 group-hover:opacity-100",
                )}
              />
            </div>
          </div>
        );
      })}
    </div>
  );
}
