import { X } from "lucide-react";
import { useLayoutEffect, useRef, useState } from "react";
import { cn, line, outline } from "./ui";

export function Dialog({
  title,
  close,
  className,
  busy = false,
  children,
}: {
  title: string;
  close: () => void;
  className?: string;
  busy?: boolean;
  children: React.ReactNode;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  // A field can only take the focus once the dialog is open, so what is in it
  // follows, before anything shows.
  const [open, setOpen] = useState(false);
  useLayoutEffect(() => {
    const dialog = ref.current!;
    dialog.showModal();
    setOpen(true);
    // Closing before removal restores keyboard focus to the opener.
    return () => dialog.close();
  }, []);
  return (
    <dialog
      aria-label={title}
      ref={ref}
      className={className}
      onCancel={(e) => {
        e.preventDefault();
        if (!busy) close();
      }}
    >
      <div className={cn(line, "mt-0 -mr-2 mb-2.5 ml-0")}>
        <h2 className="text-lg">{title}</h2>
        <button aria-label="Close" disabled={busy} onClick={close}>
          <X />
        </button>
      </div>
      {open && children}
    </dialog>
  );
}

/** The buttons that end a dialog. The main one goes last, on the right. */
export function DialogActions({
  cancel,
  label = "Cancel",
  busy = false,
  note,
  children,
}: {
  cancel: () => void;
  label?: string;
  busy?: boolean;
  /** Shown on the left: a line of text, or a button that isn't an ending. */
  note?: React.ReactNode;
  children?: React.ReactNode;
}) {
  return (
    <div className="mt-6 flex items-center justify-end gap-2">
      {note && <div className="mr-auto min-w-0">{note}</div>}
      <button
        type="button"
        className={outline}
        disabled={busy}
        onClick={cancel}
      >
        {label}
      </button>
      {children}
    </div>
  );
}
