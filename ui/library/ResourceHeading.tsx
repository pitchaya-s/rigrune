import type { ReactNode } from "react";
import { DetailsButton } from "../components/WorkspacePanels";
import { MenuButton, type MenuItem } from "../components/ContextMenu";
import { cn } from "../components/ui";

/** The top of a details pane. It lines up with the page's own top bar. */
export function ResourceHeading({
  name = "Details",
  kind,
  menu,
  close,
  busy,
  children,
  className,
}: {
  name?: string;
  kind?: string;
  menu?: MenuItem[];
  close: () => void;
  busy?: boolean;
  children?: ReactNode;
  className?: string;
}) {
  return (
    <div
      className={cn(
        "sticky top-0 z-1 flex h-15 items-center gap-2.5 border-b border-line bg-surface",
        className,
      )}
    >
      {children}
      <div className="min-w-0 flex-1">
        <h2 className="truncate text-md" title={name}>
          {name}
        </h2>
        {kind && <small className="block truncate">{kind}</small>}
      </div>
      <div className="-mr-2 flex shrink-0">
        {menu && (
          <MenuButton
            label="More actions"
            menu={"Actions for " + name}
            items={menu}
            end
          />
        )}
        <DetailsButton open disabled={busy} onClick={close} />
      </div>
    </div>
  );
}
