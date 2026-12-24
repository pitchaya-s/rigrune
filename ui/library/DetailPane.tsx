import {
  lazy,
  Suspense,
  useEffect,
  useLayoutEffect,
  useState,
  type ReactNode,
} from "react";
import { Maximize2, Minimize2 } from "lucide-react";
import { DetailsButton } from "../components/WorkspacePanels";
import { short } from "../app/navigation";
import { cn, line } from "../components/ui";
import { checkSnapshot, type Machine } from "../lib/hosts";
import type { Resource, Snapshot } from "../lib/types";

const Editor = lazy(() => import("./Editor"));

type Props = {
  label: string;
  title?: string;
  path?: string;
  home: string;
  machine: Machine;
  file?: Pick<Resource, "id" | "path" | "name" | "kind"> & {
    /** A shared MCP server's config instead of the resource's file. */
    config?: boolean;
    note?: { text: string; revision: string };
  };
  changed: (snapshot: Snapshot) => void;
  setBusy: (busy: boolean) => void;
  busy: boolean;
  close: () => void;
  /** After an edit. The pane closes unless this says what to do instead. */
  saved?: () => void;
  hide?: () => void;
  /** Full screen, for one without a file. */
  expands?: boolean;
  navigation?: ReactNode;
  children?: ReactNode;
  className?: string;
};

// Keep one editor mounted when expanding so the selection, undo stack and
// scroll position survive both transitions.
export function DetailPane({
  label,
  title,
  path,
  home,
  machine,
  file,
  changed,
  setBusy,
  busy,
  close,
  saved = close,
  hide = close,
  expands,
  navigation,
  children,
  className,
}: Props) {
  const [full, setFull] = useState(false);
  const [draft, setDraft] = useState(false);
  const locked = draft || full;
  useLayoutEffect(() => {
    if (!locked) return;
    setBusy(true);
    return () => setBusy(false);
  }, [locked, setBusy]);

  useEffect(() => {
    function escape(event: KeyboardEvent) {
      if (
        event.key !== "Escape" ||
        event.defaultPrevented ||
        document.querySelector("dialog[open]")
      )
        return;
      if (full) setFull(false);
      else if (!busy && !draft) close();
    }
    window.addEventListener("keydown", escape);
    return () => window.removeEventListener("keydown", escape);
  }, [full, busy, draft, close]);

  const expandLabel = full ? "Exit full screen" : "Full screen";
  return (
    <aside
      aria-label={label}
      className={cn(
        "flex min-h-0 min-w-0 flex-col border-l border-line bg-surface text-sm",
        !full && className,
        full && "fixed inset-0 z-50 h-full w-full border-0",
      )}
    >
      {title && (
        <div className="shrink-0 border-b border-line px-5 @max-[350px]/pane:px-3">
          <div className={cn(line, "h-15")}>
            <div className="min-w-0">
              <h2 className="truncate text-md" title={title}>
                {title}
              </h2>
              {path && (
                <div
                  dir="rtl"
                  className="truncate text-left text-xs text-muted"
                  title={path}
                >
                  <bdi>
                    {short(path, home)}
                    {machine.alias && " on " + machine.alias}
                  </bdi>
                </div>
              )}
            </div>
            <div className="-mr-2 flex shrink-0 gap-1 text-muted">
              {(file || expands) && (
                <button
                  title={expandLabel}
                  aria-label={expandLabel}
                  onClick={() => setFull(!full)}
                >
                  {full ? <Minimize2 /> : <Maximize2 />}
                </button>
              )}
              {!full && (
                <DetailsButton open disabled={busy || draft} onClick={hide} />
              )}
            </div>
          </div>
          {(!full || expands) && navigation}
        </div>
      )}
      {file ? (
        <Suspense fallback={<p className="p-5">Loading file…</p>}>
          <Editor
            key={file.id + (file.config ? ":config" : "")}
            item={file}
            home={home}
            machine={machine}
            lock={setDraft}
            done={(next) => {
              changed(checkSnapshot(next));
              setFull(false);
              saved();
            }}
          />
        </Suspense>
      ) : (
        children
      )}
    </aside>
  );
}
