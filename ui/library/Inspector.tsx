import { DetailsButton } from "../components/WorkspacePanels";
import { CollectionFolder } from "../components/CollectionFolder";
import { ExternalLink, FileText, Plus, Boxes, X, Tags } from "lucide-react";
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
import { suggested } from "./organization";
import React from "react";
import {
  bareInput,
  chip,
  chips,
  cn,
  empty,
  inputBox,
  line,
  outline,
} from "../components/ui";

// Paragraphs directly in the panel.
const paragraph = "mt-2.5 mb-3.5";

export function Inspector({
  snapshot,
  item,
  setInspector,
  open,
  inspect,
  machine,
  request,
  setProblem,
  labels,
  setSelected,
  navigate,
  similar,
  setFocus,
  update,
  active,
}: {
  snapshot: Snapshot;
  item: Resource | undefined;
  setInspector: (v: boolean) => void;
  open: Open;
  inspect: (id: string) => void;
  machine: Machine;
  request: (payload: object) => Promise<unknown>;
  setProblem: (s: string) => void;
  labels: (id: string) => Labels;
  setSelected: (ids: string[]) => void;
  navigate: Navigate;
  similar: Map<string, Resource[]>;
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
  return (
    <section className="overflow-auto border-l border-line px-5.5 pt-4 pb-8 [scrollbar-width:thin] max-[1150px]:p-3.75 motion-full:animate-panel-in motion-full:*:animate-content-in">
      <div className={line}>
        <h3 className="m-0">Details</h3>
        <DetailsButton open onClick={() => setInspector(false)} />
      </div>
      {item ? (
        <React.Fragment key={item.id}>
          <div className="mt-3.5 mb-1 flex items-center gap-3">
            <IconPicker
              item={item}
              catalog={c}
              save={(icon, color) =>
                update([item.id], (l) => {
                  if (icon) l.icon = icon;
                  else delete l.icon;
                  if (color) l.icon_color = color;
                  else delete l.icon_color;
                })
              }
            />
            <div className="min-w-0">
              <h2 className="truncate" title={item.name}>
                {item.name}
              </h2>
              <small className="mt-0.5 block">
                {item.kind === "MCP" ? "MCP server" : item.kind}
                <span className="ml-2.5 text-muted">{item.scope}</span>
              </small>
            </div>
          </div>
          <p className={paragraph}>
            {item.description || "No description in the skill header."}
          </p>
          <div className="flex flex-wrap items-center gap-2.25">
            <button className={outline} onClick={() => inspect(item.id)}>
              <FileText />
              Inspect file
            </button>
            {!machine.alias && (
              <button
                title="Open in external editor"
                aria-label="Open in external editor"
                onClick={() =>
                  request({ action: "external", id: item.id }).catch((e) =>
                    setProblem(String(e)),
                  )
                }
              >
                <ExternalLink />
              </button>
            )}
          </div>
          <h3>{item.scope} location</h3>
          <Location path={item.path} home={home} />
          {Object.entries(c.origins ?? {})
            .filter(([dir]) => item.path.startsWith(dir + "/"))
            .map(([dir, origin]) => (
              <p key={dir} className={paragraph}>
                Imported from {origin}
              </p>
            ))}
          {!!item.links?.length && (
            <>
              <h3>Linked locations</h3>
              {item.links.map((path) => (
                <Location key={path} path={path} home={home} />
              ))}
            </>
          )}
          <h3>Potential readers</h3>
          {Object.keys(item.locations ?? {}).length > 1 ? (
            Object.entries(item.locations!).map(([place, names]) => (
              <div key={place} className="mt-2 mb-3 text-sm">
                <b
                  className="mb-1.5 block truncate font-[590] text-ink"
                  title={place}
                >
                  {short(place, home)}
                </b>
                <Readers names={names} />
              </div>
            ))
          ) : item.readers.length ? (
            <Readers names={item.readers} />
          ) : (
            <p className={paragraph}>No harness reads this location.</p>
          )}
          <div className={cn(line, "mt-5.5 mb-2")}>
            <h3 className="m-0">Collections</h3>
            <button
              className="p-1"
              title="Edit collections"
              aria-label="Edit collections"
              onClick={() => {
                setSelected([]);
                open("organize");
              }}
            >
              <Plus />
            </button>
          </div>
          <div className={chips}>
            {labels(item.id).groups.map((g) => (
              <button
                key={g}
                className={cn(chip, "max-w-full")}
                title={memberships[g]?.[item.id]?.join(", ")}
                onClick={() => navigate("group:" + g)}
              >
                <CollectionFolder name={g} catalog={c} />
                <span>{g}</span>
              </button>
            ))}
            {!labels(item.id).groups.length && (
              <small className="py-0.5">Not in a collection.</small>
            )}
          </div>
          {similar.has(item.id) && (
            <>
              <h3>Similar names</h3>
              {similar
                .get(item.id)!
                .filter((r) => r.id !== item.id)
                .map((r) => (
                  <button
                    key={r.id}
                    className="mb-1.5 block w-full p-0 hover:[&_code]:text-purple"
                    onClick={() => {
                      navigate(all);
                      setFocus(r.id);
                    }}
                  >
                    <Location path={r.path} home={home} />
                  </button>
                ))}
            </>
          )}
          <h3>Tags</h3>
          <div className={chips}>
            {!labels(item.id).tags.length && (
              <small className="py-0.5">No tags yet.</small>
            )}
            {labels(item.id).tags.map((t) => (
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
          </div>
          <form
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
            <label className={cn(inputBox, "mt-2.25")}>
              <Tags />
              <input
                className={bareInput}
                name="tag"
                maxLength={50}
                aria-label="Add tag"
                placeholder="Add tag and press Enter"
              />
            </label>
          </form>
          {suggestions.length > 0 && (
            <div className={cn(chips, "mt-2.25 items-center")}>
              <small>Suggested</small>
              {suggestions.map((t) => (
                <button
                  key={t}
                  className={cn(chip, "bg-bg text-muted")}
                  title={"Add tag " + t}
                  onClick={() => update([item.id], (l) => l.tags.push(t))}
                >
                  <span>+ {t}</span>
                </button>
              ))}
            </div>
          )}
          <h3>Assigned through</h3>
          {active(item.id).map((a) => (
            <p key={JSON.stringify(a.target)} className={paragraph}>
              <b className="inline-flex min-w-0 items-center gap-1.75 align-top font-[590] text-ink">
                <HarnessLogo name={a.target.harness} />
                {a.target.group} for {a.target.harness}
              </b>
              , {a.target.project ? short(a.target.project, home) : "Home"}
              <br />
              {memberships[a.target.group]?.[item.id]?.join(", ") ||
                "Retained until assignment update"}
            </p>
          ))}
          {!active(item.id).length && (
            <p className={paragraph}>
              No RigRune assignments. External installations are unaffected.
            </p>
          )}
        </React.Fragment>
      ) : (
        <div className={empty}>
          <Boxes />
          Select a resource to inspect it.
        </div>
      )}
    </section>
  );
}

function Location({ path, home }: { path: string; home: string }) {
  return (
    <code className="truncate text-left" title={path} dir="rtl">
      <bdi>{short(path, home)}</bdi>
    </code>
  );
}

function Readers({ names }: { names: string[] }) {
  return (
    <ul className="mt-2 mb-3.5 flex list-none flex-wrap gap-1.5 p-0">
      {names.map((name) => (
        <li
          key={name}
          className="inline-flex items-center gap-1.5 rounded-full border border-line py-0.75 pr-2.25 pl-1.5 text-xs"
        >
          <HarnessLogo name={name} />
          {name}
        </li>
      ))}
    </ul>
  );
}
