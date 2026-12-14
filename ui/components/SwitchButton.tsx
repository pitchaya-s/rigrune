import { cn } from "./ui";

export function SwitchButton({
  title,
  on,
  set,
  disabled,
}: {
  title: string;
  on: boolean;
  set: (on: boolean) => void;
  disabled?: boolean;
}) {
  return (
    <button
      role="switch"
      disabled={disabled}
      aria-label={title}
      aria-checked={on}
      onClick={() => set(!on)}
      className="h-5.5 w-9.5 shrink-0 justify-start rounded-full bg-muted p-0.75 hover:bg-muted aria-checked:bg-accent aria-checked:hover:bg-accent-hover"
    >
      <span
        className={cn(
          "size-4 rounded-full bg-white shadow-xs transition-transform",
          on && "translate-x-4",
        )}
      />
    </button>
  );
}
