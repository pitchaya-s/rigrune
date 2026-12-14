import { X } from "lucide-react";
import { useLayoutEffect, useRef } from "react";
import { cn, line } from "./ui";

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
  useLayoutEffect(() => {
    const dialog = ref.current!;
    dialog.showModal();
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
        <h2 className="text-[18px]">{title}</h2>
        <button aria-label="Close" disabled={busy} onClick={close}>
          <X />
        </button>
      </div>
      {children}
    </dialog>
  );
}
