import { ChevronRight } from "lucide-react";
import {
  gridHeader,
  gridRow,
  sortRows,
  useTableSort,
} from "../components/ResourceGrid";
import { cn } from "../components/ui";
import { useTableColumns } from "../components/useTableColumns";
import { ago } from "../library/activity";
import { useNow } from "../lib/now";
import { when } from "../lib/when";
import { usePreferences } from "../settings/preferences";
import { typeName, types, type Row } from "./notes";

type SortKey = "name" | "project" | "type" | "changed";
const order = Object.keys(types);
const warnings = {
  read: "",
  cut: "Past the end of what Claude Code reads",
  missing: "Not in the index",
};

export function NoteTable({
  rows,
  current,
  open,
}: {
  rows: Row[];
  current?: string;
  open: (file: string) => void;
}) {
  const {
    compact: [compact],
  } = usePreferences();
  const { header, widths, remaining, divider, resetButton } = useTableColumns(
    "memory:column-widths",
    [180, 80, 150],
    (width, gap) => {
      const space = width - 28 - 3 * gap;
      const project = Math.min(170, Math.round(space * 0.2));
      return { space, defaults: [space - project - 200, project] };
    },
  );
  // The date is the first to go when the list gets narrow.
  const dated = remaining >= 175;
  const grid = {
    gridTemplateColumns: `${widths[0]}px ${widths[1]}px minmax(0,1fr) ${dated ? "84px " : ""}28px`,
  };
  const now = useNow();
  const { sort, heading } = useTableSort<SortKey>();
  const sorted = sortRows(rows, sort, {
    name: (row) => row.name.toLowerCase(),
    project: (row) => row.folder.name.toLowerCase(),
    type: ({ note }) => (order.indexOf(note.type ?? "") + 9) % 9,
    changed: ({ note }) => -(note.changed ?? 0),
  });
  const column = (key: SortKey, label: string, resize?: 0 | 1) => (
    <div
      role="columnheader"
      className="relative flex min-w-0 items-center self-stretch"
    >
      {heading(key, label, key === "changed")}
      {resize !== undefined && divider(resize, label)}
    </div>
  );
  return (
    <div role="table" aria-label="Notes">
      <div role="row" ref={header} style={grid} className={gridHeader}>
        {column("name", "Note", 0)}
        {column("project", "Project", 1)}
        {column("type", "Type")}
        {dated && column("changed", "Changed")}
        <div role="columnheader" className="grid">
          <span className="sr-only">Details</span>
          {resetButton}
        </div>
      </div>
      {sorted.map(({ note, folder }) => {
        const selected = current === note.file;
        const warning = warnings[note.listed];
        return (
          <div
            key={note.file}
            role="row"
            aria-selected={selected}
            style={grid}
            className={gridRow(compact, selected)}
            onClick={() => open(note.file)}
          >
            <div role="cell" className="min-w-0">
              <button className="block max-w-full justify-start truncate p-0 text-left font-medium text-ink hover:bg-transparent hover:text-purple">
                {note.title}
              </button>
              {(warning || note.about) && (
                <span
                  className="mt-0.5 block truncate text-xs text-muted"
                  title={note.about}
                >
                  {warning && <span className="text-warn">{warning}</span>}
                  {warning && note.about && ". "}
                  {note.about}
                </span>
              )}
            </div>
            <div
              role="cell"
              className="truncate"
              title={folder.project ?? folder.path}
            >
              {folder.name}
              {folder.gone && <span className="text-muted">, gone</span>}
            </div>
            <div role="cell" className="truncate text-xs text-muted">
              {typeName(note.type)}
            </div>
            {dated && (
              <div
                role="cell"
                className="truncate text-xs text-muted tabular-nums"
                title={note.changed ? when(note.changed, now) : undefined}
              >
                {note.changed
                  ? ago(new Date(note.changed * 1000).toISOString(), now)
                  : ""}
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
