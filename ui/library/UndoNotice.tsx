import { Undo2, X } from "lucide-react";
import type { LibraryWorkspace } from "../app/useLibraryWorkspace";
import { cn, line } from "../components/ui";

/** Says what just happened, for as long as it's the latest change. */
export function UndoNotice({
  model: {
    snapshot,
    library: { busy, load },
  },
  review,
  children,
  close,
}: {
  model: LibraryWorkspace;
  review: string;
  children: string;
  close: () => void;
}) {
  if (snapshot.history.restore?.id !== review || snapshot.history.pending)
    return null;
  return (
    <div
      role="status"
      className={cn(line, "bg-mint py-0.75 pr-4.75 pl-6.5 text-sm text-green")}
    >
      <span className="mr-auto">{children}</span>
      <button
        disabled={busy}
        onClick={() => load({ action: "restore", id: review }, close)}
      >
        <Undo2 />
        Undo
      </button>
      <button aria-label="Dismiss" onClick={close}>
        <X />
      </button>
    </div>
  );
}
