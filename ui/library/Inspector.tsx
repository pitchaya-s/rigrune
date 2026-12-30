import { deleteItem, FileActions, fileMenu } from "./FileActions";
import { place } from "./place";
import { ResourceHeading } from "./ResourceHeading";
import { CollectionFolder } from "../components/CollectionFolder";
import { Plus, Boxes, Share2, X } from "lucide-react";
import { type Open, type Navigate, short, all } from "../app/navigation";
import {
  type Snapshot,
  type Resource,
  type Labels,
  type Assignment,
  toggle,
} from "../lib/types";
import { type Machine } from "../lib/hosts";
import { IconPicker } from "./IconPicker";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import { deployable, displayName, kindName } from "../lib/kinds";
import type { Activity } from "./activity";
import { OtherVersions } from "./OtherVersions";
import { UseSummary } from "./UseSummary";
import type { Copying } from "./useCopyToLibrary";
import { suggested } from "./organization";
import React, { type ComponentProps } from "react";
import { chip, chips, cn, empty, outline } from "../components/ui";

export function Inspector({
  remove,
  copying,
  snapshot,
  item,
  setInspector,
  open,
  inspect,
  machine,
  changed,
  request,
  setProblem,
  labels,
  setSelected,
  navigate,
  copies,
  similar,
  share,
  setFocus,
  update,
  active,
  activity,
}: {
  activity?: Activity;
  remove?: (ids: string[]) => void;
  copying: Copying;
  snapshot: Snapshot;
  item: Resource | undefined;
  setInspector: (v: boolean) => void;
  open: Open;
  inspect: (id: string) => void;
  machine: Machine;
  changed: (snapshot: Snapshot) => void;
  request: (payload: object) => Promise<unknown>;
  setProblem: (s: string) => void;
  labels: (id: string) => Labels;
  setSelected: (ids: string[]) => void;
  navigate: Navigate;
  copies: Map<string, Resource[]>;
  similar: Map<string, Resource[]>;
  /** Opens the sharing settings of a server. */
  share: (id: string) => void;
  setFocus: (id: string) => void;
  update: (
    ids: string[],
    edit: (l: Labels) => void,
    after?: () => void,
  ) => void;
  active: (id: string) => Assignment[];
}) {
  const { catalog: c, home, memberships } = snapshot;
  const suggestions = item
    ? suggested(item).filter((t) => !labels(item.id).tags.includes(t))
    : [];
  const heading = (props: Partial<ComponentProps<typeof ResourceHeading>>) => (
    <ResourceHeading
      close={() => setInspector(false)}
      className="-mx-5.5 mb-4 px-5.5 max-[1150px]:-mx-3.75 max-[1150px]:px-3.75"
      {...props}
    />
  );
  const openCollection = (group: string) => {
    navigate("group:" + group);
    if (item) setFocus(item.id);
  };
  const groups = item ? labels(item.id).groups : [];
  const tags = item ? labels(item.id).tags : [];
  const deployments = item ? active(item.id) : [];
  const places = Object.entries(item?.locations ?? {});
  const server = item && snapshot.inventory.shared?.[item.id];
  const missing = item && snapshot.inventory.missing?.[item.id];
  return (
    <section className="overflow-auto border-l border-line px-5.5 pb-8 [scrollbar-width:thin] max-[1150px]:px-3.75 motion-full:animate-panel-in motion-full:*:animate-content-in">
      {item ? (
        <React.Fragment key={item.id}>
          {heading({
            name: displayName(item),
            kind: server ? "Shared MCP server" : kindName(item.kind),
            menu: server
              ? remove && [deleteItem(() => remove([item.id]))]
              : fileMenu({
                  id: item.id,
                  path: item.path,
                  machine,
                  request,
                  setProblem,
                  remove: remove && (() => remove([item.id])),
                  test:
                    item.kind === "Skill"
                      ? () => {
                          setSelected([]);
                          open("test");
                        }
                      : undefined,
                }),
            children: <IconPicker item={item} catalog={c} update={update} />,
          })}
          {item.description && (
            <p className="mt-0 mb-4 text-ink">{item.description}</p>
          )}
          <FileActions
            kind={item.kind}
            inspect={() => inspect(item.id)}
            deploy={
              deployable(item.kind)
                ? () => {
                    setSelected([]);
                    open("deploy");
                  }
                : undefined
            }
          />
          <h3>Location</h3>
          {server ? (
            <>
              <span className="block text-sm">{place(item, snapshot)}</span>
              <button className={textLink} onClick={() => share(server)}>
                Show in MCP servers
              </button>
            </>
          ) : snapshot.imports.some((i) =>
              item.path.startsWith(i.path + "/"),
            ) ? (
            <span className="block text-sm wrap-anywhere" title={item.path}>
              {place(item, snapshot)}
            </span>
          ) : (
            <Location path={item.path} home={home} />
          )}
          {!server && <LeadsTo path={item.path} snapshot={snapshot} />}
          {item.links?.map((path) => (
            <Location key={path} path={path} home={home} linked />
          ))}
          <CopyToLibrary item={item} copying={copying} />
          {Object.entries(c.origins ?? {})
            .filter(([dir]) => item.path.startsWith(dir + "/"))
            .map(([dir, origin]) => (
              <p key={dir} className="mt-1 mb-0" title={origin}>
                Imported from{" "}
                {origin.replace(/@([0-9a-f]{7})[0-9a-f]+$/, ", commit $1")}
              </p>
            ))}
          {missing && (
            <p className="mt-1 mb-0 text-warn wrap-anywhere" title={missing}>
              Its program {short(missing, home)} isn't installed here.
            </p>
          )}
          <h3>Harnesses that read it</h3>
          {places.length > 1 ? (
            places.map(([place, names]) => (
              <div key={place} className="mb-3">
                <span className="mb-1 block truncate" title={place}>
                  {short(place, home)}
                </span>
                <Readers names={names} />
              </div>
            ))
          ) : item.readers.some((name) => name !== "Local folder") ? (
            <Readers names={item.readers} />
          ) : (
            <p className="m-0">No harness reads it here.</p>
          )}
          <UseSummary item={item} activity={activity} />
          {deployments.length > 0 && (
            <>
              <h3>Deployed through</h3>
              <DeployedThrough
                assignments={deployments}
                snapshot={snapshot}
                open={openCollection}
              />
            </>
          )}
          {(
            [
              ["Duplicates", copies],
              ["Similar names", similar],
            ] as const
          ).map(
            ([title, found]) =>
              found.has(item.id) && (
                <React.Fragment key={title}>
                  <h3>{title}</h3>
                  <OtherVersions
                    label={title}
                    item={item}
                    others={found.get(item.id)!}
                    snapshot={snapshot}
                    machine={machine}
                    changed={changed}
                    show={(id) => {
                      navigate(all);
                      setFocus(id);
                    }}
                  />
                  {/* Nothing starts a server that is only in the library. */}
                  {title === "Duplicates" &&
                    item.kind === "MCP" &&
                    [item, ...found.get(item.id)!].some(
                      (r) => r.scope !== "Source",
                    ) && (
                      <button
                        className={cn(outline, "mt-2.5")}
                        onClick={() => share(item.id)}
                      >
                        <Share2 /> Share one server
                      </button>
                    )}
                </React.Fragment>
              ),
          )}
          <h3>Collections</h3>
          <div className={chips}>
            {groups.map((g) => (
              <button
                key={g}
                className={cn(chip, "max-w-full")}
                title={memberships[g]?.[item.id]?.join(", ")}
                onClick={() => openCollection(g)}
              >
                <CollectionFolder name={g} catalog={c} />
                <span>{g}</span>
              </button>
            ))}
            <button
              className={adder}
              title="Edit collections"
              aria-label="Edit collections"
              onClick={() => {
                setSelected([]);
                open("organize");
              }}
            >
              <Plus />
              {!groups.length && "Add to a collection"}
            </button>
          </div>
          <h3>Tags</h3>
          <div className={chips}>
            {tags.map((t) => (
              <button
                key={t}
                className={cn(chip, "max-w-full")}
                title="Remove tag"
                aria-label={"Remove tag " + t}
                onClick={() =>
                  update([item.id], (l) => (l.tags = toggle(l.tags, t)))
                }
              >
                <span>{t}</span>
                <X />
              </button>
            ))}
            <form
              className="min-w-24 flex-1"
              onSubmit={(e) => {
                e.preventDefault();
                const input = e.currentTarget.elements.namedItem(
                  "tag",
                ) as HTMLInputElement;
                const t = input.value.trim();
                if (t)
                  update(
                    [item.id],
                    (l) => (l.tags = [...new Set([...l.tags, t])]),
                  );
                input.value = "";
              }}
            >
              <input
                className="h-7 min-h-0! border-transparent! bg-transparent! px-1.75! py-0! text-xs! hover:bg-bg! focus:border-line! focus:bg-surface!"
                name="tag"
                maxLength={50}
                aria-label="Add tag"
                placeholder="Add tag…"
              />
            </form>
          </div>
          {suggestions.length > 0 && (
            <div className={cn(chips, "mt-1.5")}>
              {suggestions.map((t) => (
                <button
                  key={t}
                  className={cn(chip, "bg-transparent text-muted hover:bg-bg")}
                  title={"Add suggested tag " + t}
                  onClick={() => update([item.id], (l) => l.tags.push(t))}
                >
                  <Plus />
                  <span>{t}</span>
                </button>
              ))}
            </div>
          )}
        </React.Fragment>
      ) : (
        <>
          {heading({})}
          <div className={empty}>
            <Boxes />
            Select a resource to inspect it.
          </div>
        </>
      )}
    </section>
  );
}

// Quiet enough to sit beside the collections a resource is already in.
const adder =
  "min-h-0 gap-1.25 rounded-sm px-1.75 py-1 text-xs font-normal text-muted hover:text-ink [&_svg]:size-3.5";

const textLink = "p-0 text-xs text-purple hover:bg-transparent hover:underline";

/** Under the place of what only a harness or a project has. */
export function CopyToLibrary({
  item,
  copying: { able, copy },
}: {
  item: Resource;
  copying: Copying;
}) {
  if (!able(item)) return null;
  return (
    <button
      className={cn(textLink, "mt-1 block")}
      title="Give the library its own copy, for collections to use"
      disabled={!copy}
      onClick={() => copy?.([item.id])}
    >
      Copy to library
    </button>
  );
}

/** The file behind a settings file that is a link, which edits go to. */
export function LeadsTo({
  path,
  snapshot: { inventory, home },
}: {
  path: string;
  snapshot: Snapshot;
}) {
  const real = inventory.linked?.[path];
  if (!real) return null;
  return (
    <span className="block text-sm wrap-anywhere" title={real}>
      <span className="text-muted">Links to </span>
      {short(real, home)}
    </span>
  );
}

function Location({
  path,
  home,
  linked,
}: {
  path: string;
  home: string;
  linked?: boolean;
}) {
  return (
    <span className="block text-sm wrap-anywhere" title={path}>
      {linked && <span className="text-muted">Linked from </span>}
      {short(path, home)}
    </span>
  );
}

function Readers({ names }: { names: string[] }) {
  return (
    <ul className="m-0 flex list-none flex-wrap gap-x-3.5 gap-y-1.5 p-0">
      {names.map((name) => (
        <li key={name} className="inline-flex items-center gap-1.5 text-sm">
          <HarnessLogo name={name} className="size-3.5" />
          {name}
        </li>
      ))}
    </ul>
  );
}

function DeployedThrough({
  assignments,
  snapshot,
  open,
}: {
  assignments: Assignment[];
  snapshot: Snapshot;
  open: (group: string) => void;
}) {
  const rows = new Map<
    string,
    { group: string; project: string | null; harnesses: Set<string> }
  >();
  for (const { target } of assignments) {
    const { group, project, harness } = target;
    const key = JSON.stringify([group, project]);
    const row = rows.get(key) ?? {
      group,
      project,
      harnesses: new Set<string>(),
    };
    row.harnesses.add(harness);
    rows.set(key, row);
  }
  return (
    <ul aria-label="Deployed through" className="m-0 list-none space-y-2.5 p-0">
      {[...rows].map(([key, { group, project, harnesses }]) => (
        <li key={key} className="space-y-1.5">
          <div className="flex flex-wrap items-center justify-between gap-x-2 gap-y-1">
            <button
              className="gap-1.5 p-0 text-sm font-normal text-ink hover:bg-transparent hover:text-purple"
              title={"Open " + group}
              onClick={() => open(group)}
            >
              <CollectionFolder name={group} catalog={snapshot.catalog} />
              <span>{group}</span>
            </button>
            <span
              className="min-w-0 text-xs wrap-anywhere text-muted"
              title={project ?? undefined}
            >
              {project ? short(project, snapshot.home) : "Home"}
            </span>
          </div>
          <div className="flex flex-wrap items-center gap-1.5">
            {[...harnesses].map((name) => (
              <span key={name} title={name} role="img" aria-label={name}>
                <HarnessLogo name={name} className="block size-4" />
              </span>
            ))}
          </div>
        </li>
      ))}
    </ul>
  );
}
