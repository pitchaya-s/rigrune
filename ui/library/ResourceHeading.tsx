import type { ReactNode } from "react";
import { DetailsButton } from "../components/WorkspacePanels";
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
  children,
}: {
  name: string;
  kind: string;
  scope?: string;
  children: ReactNode;
}) {
  return (
    <div className="mt-3.5 mb-1 flex items-center gap-3">
      {children}
      <div className="min-w-0">
        <h2 className="truncate" title={name}>
          {name}
        </h2>
        <small className="mt-0.5 block">
          {kind === "MCP" ? "MCP server" : kind}
          <span className="ml-2.5 text-muted">{scope}</span>
        </small>
      </div>
    </div>
  );
}
