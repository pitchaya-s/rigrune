import type { ReactNode } from "react";
import { ExternalLink, FileText } from "lucide-react";
import { outline } from "../components/ui";
import type { Machine } from "../lib/hosts";

export function FileActions({
  id,
  machine,
  inspect,
  request,
  setProblem,
  busy,
  children,
}: {
  id: string;
  machine: Machine;
  inspect: () => void;
  request: (payload: object) => Promise<unknown>;
  setProblem: (message: string) => void;
  busy?: boolean;
  children?: ReactNode;
}) {
  return (
    <div className="flex flex-wrap items-center gap-2.25">
      <button className={outline} disabled={busy} onClick={inspect}>
        <FileText />
        Inspect file
      </button>
      {!machine.alias && (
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
      {children}
    </div>
  );
}
