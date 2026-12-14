import { X } from "lucide-react";
import { useEffect, useRef } from "react";
import { cn, line } from "./ui";

export function Dialog({
  title,
  close,
  className,
  children,
}: {
  title: string;
  close: () => void;
  className?: string;
  children: React.ReactNode;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    ref.current?.showModal();
  }, []);
  return (
    <dialog
      aria-label={title}
      ref={ref}
      className={className}
      onCancel={(e) => {
        e.preventDefault();
        close();
      }}
    >
      <div className={cn(line, "mt-0 -mr-2 mb-2.5 ml-0")}>
        <h2 className="text-[18px]">{title}</h2>
        <button aria-label="Close" onClick={close}>
          <X />
        </button>
      </div>
      {children}
    </dialog>
  );
}
