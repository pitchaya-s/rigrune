import {
  Copy,
  ExternalLink,
  FlaskConical,
  LayoutGrid,
  Pencil,
  Trash2,
} from "lucide-react";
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
        <Pencil />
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

export const deleteItem = (remove: () => void): MenuItem => ({
  label: "Delete resource",
  icon: <Trash2 />,
  danger: true,
  onSelect: remove,
});

export const testItem = (test: () => void): MenuItem => ({
  label: "Test with prompts…",
  icon: <FlaskConical />,
  onSelect: test,
});

/** Less frequent actions, behind the button beside a resource's name. */
export function fileMenu({
  id,
  path,
  machine,
  request,
  setProblem,
  remove,
  test,
}: {
  id: string;
  path: string;
  machine: Machine;
  request: (payload: object) => Promise<unknown>;
  setProblem: (message: string) => void;
  remove?: () => void;
  /** Only for a skill. */
  test?: () => void;
}): MenuItem[] {
  return [
    ...(test ? [testItem(test)] : []),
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
    ...(remove ? (["separator", deleteItem(remove)] as MenuItem[]) : []),
  ];
}
