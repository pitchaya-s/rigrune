import type { Resource } from "../lib/types";
import { inspectLabel } from "./inspection";
import { ExternalLink, FileText } from "lucide-react";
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
  sharedConfig = false,
}: {
  id: string;
  kind: Resource["kind"];
  machine: Machine;
  inspect: () => void;
  request: (payload: object) => Promise<unknown>;
  setProblem: (message: string) => void;
  busy?: boolean;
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
    </div>
  );
}
