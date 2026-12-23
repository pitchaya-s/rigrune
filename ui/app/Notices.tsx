import { cn, line, outline, placeholder } from "../components/ui";
import type { Catalog, Snapshot } from "../lib/types";
import { short } from "./navigation";
import { notices } from "./scanNotices";

export function Notices({
  snapshot,
  busy,
  save,
}: {
  snapshot: Snapshot;
  busy: boolean;
  save: (edit: (catalog: Catalog) => void) => void;
}) {
  const { home, inventory } = snapshot;
  if (!inventory.warnings.length)
    return (
      <p className={placeholder}>
        No problems reported in the checked locations.
      </p>
    );
  return (
    <ul className="m-0 list-none p-0">
      {notices(inventory.warnings, home).map(({ path, text, folder }, i) => (
        <li
          key={i}
          className={cn(line, "border-b border-line py-2.5 last:border-0")}
        >
          <div className="min-w-0 flex-1 text-sm leading-normal wrap-anywhere">
            {path && (
              <code className="whitespace-normal" title={path}>
                {short(path, home)}
              </code>
            )}
            <p className="m-0">{text}</p>
          </div>
          {folder && (
            <button
              className={cn(outline, "min-h-8")}
              aria-label={"Add " + short(folder, home)}
              disabled={busy}
              onClick={() => save((d) => d.sources.push(folder))}
            >
              Add folder
            </button>
          )}
        </li>
      ))}
    </ul>
  );
}
