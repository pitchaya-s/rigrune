import { FileText, ListPlus, Trash2 } from "lucide-react";
import { alert, cn, line, outline } from "../components/ui";
import type { Note } from "./notes";

const button = cn(outline, "min-h-8 px-2.5 text-xs");
const warning = cn(alert, "mt-2.5 mb-0 py-1.5 text-xs leading-normal");

/** What to do with the note in the details pane, above its text. */
export function NoteActions({
  note,
  add,
  openIndex,
  relist,
  remove,
}: {
  note: Note;
  /** Missing when no harness is set up. */
  add?: () => void;
  openIndex?: () => void;
  relist: () => void;
  remove: () => void;
}) {
  return (
    <div className="pb-3">
      <div className="flex flex-wrap items-center gap-2">
        <button
          className={button}
          title="Have your harnesses read this every time they start"
          disabled={!add}
          onClick={add}
        >
          <ListPlus />
          Add to instructions
        </button>
        {openIndex && (
          <button className={button} onClick={openIndex}>
            <FileText />
            Open index
          </button>
        )}
        <button
          className={cn(button, "ml-auto hover:text-danger")}
          onClick={remove}
        >
          <Trash2 />
          Delete
        </button>
      </div>
      {note.listed === "missing" && (
        <div className={cn(line, warning)}>
          The index doesn't list it, so Claude Code may not find it.
          <button className="shrink-0 py-1 text-xs" onClick={relist}>
            Add to index
          </button>
        </div>
      )}
      {note.listed === "cut" && (
        <p className={warning}>
          Its line comes too late in the index. Claude Code stops reading before
          it.
        </p>
      )}
    </div>
  );
}
