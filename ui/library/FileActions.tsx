import type { Resource } from "../lib/types";
import { inspectLabel } from "./inspection";
import { ExternalLink, FileText, Trash2 } from "lucide-react";
import { outline } from "../components/ui";
import type { Machine } from "../lib/hosts";

export function FileActions({
  id,
  kind,
  machine,
  inspect,
  request,
  setProblem,
  busy,
  onDelete,
  sharedConfig = false,
}: {
  id: string;
  kind: Resource["kind"];
  machine: Machine;
  inspect: () => void;
  request: (payload: object) => Promise<unknown>;
  setProblem: (message: string) => void;
  busy?: boolean;
  onDelete?: () => void;
  sharedConfig?: boolean;
}) {
  return (
    <div className="flex flex-wrap items-center gap-2.25">
      <button className={outline} disabled={busy} onClick={inspect}>
        <FileText />
        {inspectLabel(kind)}
      </button>
      {!machine.alias && !sharedConfig && (
        <button
          title="Open in external editor"
          aria-label="Open in external editor"
          disabled={busy}
          onClick={() =>
            request({ action: "external", id }).catch((e) =>
              setProblem(String(e)),
            )
          }
        >
          <ExternalLink />
        </button>
      )}
      {onDelete && (
        <button
          title="Delete resource"
          aria-label="Delete resource"
          className="ml-auto hover:text-danger"
          onClick={onDelete}
        >
          <Trash2 />
        </button>
      )}
    </div>
  );
}
