import type { ReactNode } from "react";
import { DetailsButton } from "../components/WorkspacePanels";
import { MenuButton, type MenuItem } from "../components/ContextMenu";
import { line } from "../components/ui";

export function DetailsHeader({
  close,
  busy,
}: {
  close: () => void;
  busy?: boolean;
}) {
  return (
    <div className={line}>
      <h3 className="m-0">Details</h3>
      <DetailsButton open disabled={busy} onClick={close} />
    </div>
  );
}

export function ResourceHeading({
  name,
  kind,
  scope,
  menu,
  children,
}: {
  name: string;
  kind: string;
  scope?: string;
  menu?: MenuItem[];
  children: ReactNode;
}) {
  return (
    <div className="mt-3.5 mb-1 flex items-center gap-3">
      {children}
      <div className="min-w-0 flex-1">
        <h2 className="truncate" title={name}>
          {name}
        </h2>
        <small className="mt-0.5 block">
          {kind === "MCP" ? "MCP server" : kind}
          <span className="ml-2.5 text-muted">{scope}</span>
        </small>
      </div>
      {menu && (
        <MenuButton
          label="More actions"
          menu={"Actions for " + name}
          items={menu}
          end
          className="-mr-1.5 self-start"
        />
      )}
    </div>
  );
}
