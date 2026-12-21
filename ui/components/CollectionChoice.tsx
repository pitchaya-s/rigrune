import { useId, useRef, useState } from "react";
import { ChevronDown, FolderPlus } from "lucide-react";
import { CollectionFolder } from "./CollectionFolder";
import { ContextMenu, type MenuAnchor } from "./ContextMenu";
import { Dialog } from "./Dialog";
import { cn, line, primary } from "./ui";
import type { Catalog } from "../lib/types";

type Choice = {
  catalog: Catalog;
  value: string;
  choose: (collection: string) => void;
  disabled?: boolean;
};

// On a card, choosing a folder installs immediately. In review it only
// changes the destination of the pending install.
export function CollectionChoice({
  catalog,
  value,
  choose,
  disabled,
  installName,
  machine,
  onNew,
}: Choice & {
  installName?: string;
  machine?: string;
  onNew?: () => void;
}) {
  const [anchor, setAnchor] = useState<MenuAnchor>();
  const [draft, setDraft] = useState<string>();
  const label = installName
    ? "Choose collection for " + installName
    : "Choose collection";
  const name = draft?.trim() ?? "";
  const valid =
    name.split("/").every((part) => part && part.trim() === part) &&
    new TextEncoder().encode(name).length <= 180;
  return (
    <>
      <button
        type="button"
        title={label}
        aria-label={label}
        aria-haspopup="menu"
        aria-expanded={!!anchor}
        disabled={disabled}
        className={
          installName
            ? "rounded-l-none rounded-r-md border border-line px-1.5 py-1.5 text-muted hover:border-accent hover:bg-accent hover:text-white"
            : "absolute inset-y-px right-px px-2 text-muted hover:text-ink"
        }
        onClick={(e) => {
          e.currentTarget.focus();
          const r = e.currentTarget.getBoundingClientRect();
          setAnchor(
            anchor ? undefined : { x: r.right, y: r.bottom + 4, end: true },
          );
        }}
      >
        <ChevronDown className="size-3.5" />
      </button>
      {anchor && (
        <ContextMenu
          label={label}
          at={anchor}
          onClose={() => setAnchor(undefined)}
          items={[
            { heading: installName ? "Install in · " + machine : "Collection" },
            ...[...new Set([value, ...catalog.groups])]
              .filter(Boolean)
              .map((group) => ({
                label: group,
                icon: <CollectionFolder name={group} catalog={catalog} />,
                checked: group === value,
                onSelect: () => choose(group),
              })),
            "separator",
            {
              label: "New collection…",
              icon: <FolderPlus />,
              onSelect: onNew ?? (() => setDraft("")),
            },
          ]}
        />
      )}
      {draft !== undefined && (
        <Dialog
          title="Install in a new collection"
          close={() => setDraft(undefined)}
        >
          <form
            onSubmit={(e) => {
              e.preventDefault();
              if (!valid) return;
              setDraft(undefined);
              choose(name);
            }}
          >
            <p>
              {installName} · {machine}
            </p>
            <label>
              Collection name
              <input
                autoFocus
                className="mt-1.5"
                placeholder="Design/Tools"
                value={draft}
                onChange={(e) => setDraft(e.target.value)}
              />
            </label>
            <p>
              {name && !valid
                ? "Use up to 180 bytes and separate nonempty names with /."
                : "Use / to create a nested collection."}
            </p>
            <div className={cn(line, "justify-end")}>
              <button type="button" onClick={() => setDraft(undefined)}>
                Cancel
              </button>
              <button className={primary} disabled={!valid}>
                Install
              </button>
            </div>
          </form>
        </Dialog>
      )}
    </>
  );
}

export function CollectionField({
  inlineLabel,
  optional,
  ...props
}: Choice & { inlineLabel?: string; optional?: boolean }) {
  const input = useRef<HTMLInputElement>(null);
  const id = useId();
  return (
    <div className="min-w-0">
      <label className={inlineLabel ? "sr-only m-0" : "m-0"} htmlFor={id}>
        {inlineLabel ?? "Collection"}
      </label>
      <div className={cn("relative", !inlineLabel && "mt-1.5")}>
        {inlineLabel &&
          (props.catalog.groups.includes(props.value.trim()) ? (
            <CollectionFolder
              className="pointer-events-none absolute top-2.5 left-2.75"
              name={props.value.trim()}
              catalog={props.catalog}
            />
          ) : (
            <FolderPlus className="pointer-events-none absolute top-2.5 left-2.75 text-purple" />
          ))}
        <input
          ref={input}
          id={id}
          disabled={props.disabled}
          autoComplete="off"
          className={cn("pr-9", inlineLabel && "pl-9")}
          value={props.value}
          placeholder={
            optional
              ? "No collection"
              : inlineLabel
                ? "Choose a collection"
                : "Collection name"
          }
          onChange={(e) => props.choose(e.target.value)}
        />
        <CollectionChoice
          {...props}
          onNew={() => {
            props.choose("");
            requestAnimationFrame(() => input.current?.focus());
          }}
        />
      </div>
    </div>
  );
}
