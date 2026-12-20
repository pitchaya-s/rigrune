import { cn } from "../components/ui";

// Edit only the last segment so renaming a child keeps it under its parent.
export function CollectionNameInput({
  path,
  rename,
  close,
  className,
}: {
  path: string;
  rename: (from: string, to: string) => void;
  close: () => void;
  className?: string;
}) {
  const start = path.lastIndexOf("/") + 1;
  return (
    <input
      autoFocus
      aria-label="Rename collection"
      className={cn("min-w-0 px-1.5 py-1 text-sm", className)}
      defaultValue={path.slice(start)}
      onFocus={(e) => e.currentTarget.select()}
      onKeyDown={(e) => {
        if (e.nativeEvent.isComposing) return;
        if (e.key === "Escape" || e.key === "Enter") {
          e.preventDefault();
          if (e.key === "Escape")
            e.currentTarget.value = e.currentTarget.defaultValue;
          e.currentTarget.blur();
        }
      }}
      onBlur={(e) => {
        close();
        const name = e.currentTarget.value.trim();
        if (name && name !== path.slice(start))
          rename(path, path.slice(0, start) + name);
      }}
    />
  );
}
