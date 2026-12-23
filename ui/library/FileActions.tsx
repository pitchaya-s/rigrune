import { Copy, ExternalLink, FileText, LayoutGrid, Trash2 } from "lucide-react";
import type { MenuItem } from "../components/ContextMenu";
import { cn, outline } from "../components/ui";
import type { Machine } from "../lib/hosts";
import type { Resource } from "../lib/types";
import { inspectLabel } from "./inspection";

const button = cn(outline, "flex-auto px-2.5");

export function FileActions({
  kind,
  busy,
  inspect,
  deploy,
}: {
  kind: Resource["kind"];
  busy?: boolean;
  inspect: () => void;
  deploy?: () => void;
}) {
  return (
    <div className="flex flex-wrap items-center gap-2">
      <button className={button} disabled={busy} onClick={inspect}>
        <FileText />
        {inspectLabel(kind)}
      </button>
      {deploy && (
        <button className={button} disabled={busy} onClick={deploy}>
          <LayoutGrid />
          Deploy
        </button>
      )}
    </div>
  );
}

/** Less frequent actions, behind the button beside a resource's name. */
export function fileMenu({
  id,
  path,
  machine,
  request,
  setProblem,
  remove,
}: {
  id: string;
  path: string;
  machine: Machine;
  request: (payload: object) => Promise<unknown>;
  setProblem: (message: string) => void;
  remove?: () => void;
}): MenuItem[] {
  return [
    ...(machine.alias
      ? []
      : [
          {
            label: "Open in external editor",
            icon: <ExternalLink />,
            onSelect: () =>
              void request({ action: "external", id }).catch((e) =>
                setProblem(String(e)),
              ),
          },
        ]),
    {
      label: "Copy path",
      icon: <Copy />,
      onSelect: () => void navigator.clipboard?.writeText(path).catch(() => {}),
    },
    ...(remove
      ? ([
          "separator",
          {
            label: "Delete resource",
            icon: <Trash2 />,
            danger: true,
            onSelect: remove,
          },
        ] as MenuItem[])
      : []),
  ];
}
