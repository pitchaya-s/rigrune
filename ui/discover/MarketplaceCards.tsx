import { Check, Download } from "lucide-react";
import { CollectionChoice } from "../components/CollectionChoice";
import { ResourceIcon } from "../components/resources/ResourceIcon";
import { resolveIcon } from "../components/resources/icons";
import { cn, line } from "../components/ui";
import type { Catalog, Snapshot } from "../lib/types";
import { usePreferences } from "../settings/preferences";
import { publisher, type Entry } from "./catalog";
import { owned } from "./recommendations";

const compact = new Intl.NumberFormat(undefined, {
  notation: "compact",
  maximumFractionDigits: 1,
});
export type CardActions = {
  inventory: Snapshot["inventory"];
  catalog: Catalog;
  choose: (entry: Entry) => void;
  install: (entry: Entry, collection?: string) => void;
  installTarget: { group: string; machine: string };
};

export function Cards({
  entries,
  inventory,
  catalog,
  choose,
  install,
  installTarget,
  selection,
}: CardActions & {
  entries: Entry[];
  selection?: { paths: string[]; toggle: (path: string) => void };
}) {
  const {
    discoverView: [view],
  } = usePreferences();
  const list = view === "list";
  const info = cn(
    "flex items-center gap-1.25 text-xs",
    list && "justify-self-end whitespace-nowrap [grid-area:info]",
  );
  return (
    <div
      className={cn(
        "grid grid-cols-[repeat(auto-fill,minmax(min(100%,282px),1fr))] gap-4",
        list &&
          "grid-cols-[minmax(0,1fr)] gap-0 overflow-hidden rounded-2xl border border-line",
      )}
    >
      {entries.map((entry) => {
        const skill = !!entry.repo;

        const same = owned(inventory, entry);
        const unsupported = !skill && !entry.url;
        return (
          <article
            key={JSON.stringify([
              entry.repo,
              entry.name,
              entry.url,
              entry.path,
            ])}
            className={cn(
              "relative flex min-w-0 flex-col items-stretch gap-0 rounded-2xl border border-line bg-surface p-4.5 shadow-xs hover:border-[color-mix(in_srgb,var(--line),var(--purple)_55%)] hover:bg-surface hover:shadow-[0_4px_14px_#443b9317]",
              list &&
                "grid grid-cols-[36px_minmax(0,1fr)_minmax(0,2fr)_125px_90px] items-center gap-x-4 gap-y-0.5 rounded-none border-0 border-b px-4 py-3 shadow-none [grid-template-areas:'art_title_summary_kind_action'_'art_publisher_summary_info_action'] last:border-b-0 hover:bg-bg hover:shadow-none max-[760px]:grid-cols-[36px_minmax(0,1fr)_125px_90px] max-[760px]:[grid-template-areas:'art_title_kind_action'_'art_publisher_info_action'_'art_summary_summary_action']",
            )}
          >
            <span className={list ? "contents" : line}>
              <ResourceIcon
                kind={skill ? "Skill" : "MCP"}
                color={same ? catalog.labels[same.id]?.icon_color : undefined}
                icon={resolveIcon(
                  same ?? {
                    ...entry,
                    kind: skill ? "Skill" : "MCP",
                    publisher: publisher(entry),
                  },
                  catalog,
                )}
                className={cn(
                  "size-10 rounded-xl",
                  list && "size-9 [grid-area:art]",
                )}
              />
              <span
                title={entry.sources?.join(" · ")}
                className={cn(
                  "rounded-sm bg-pale px-2 py-1 text-2xs font-semibold text-purple",
                  !skill && "bg-mint text-green",
                  list && "justify-self-end [grid-area:kind]",
                )}
              >
                {selection && entry.path ? (
                  <label className="relative z-1 m-0 flex items-center gap-1 cursor-pointer">
                    <input
                      type="checkbox"
                      aria-label={"Select " + entry.path}
                      checked={selection.paths.includes(entry.path)}
                      onChange={() => selection.toggle(entry.path!)}
                    />{" "}
                    Select
                  </label>
                ) : skill ? (
                  entry.sources?.length ? (
                    entry.sources[0] +
                    (entry.sources.length > 1
                      ? " +" + (entry.sources.length - 1)
                      : "")
                  ) : (
                    "Skill"
                  )
                ) : (
                  "MCP server"
                )}
              </span>
            </span>
            <button
              disabled={unsupported}
              aria-label={"Review " + (entry.title ?? entry.name)}
              title={
                entry.sources
                  ? "Indexed by " + entry.sources.join(", ")
                  : undefined
              }
              onClick={() => choose(entry)}
              className={cn(
                "block p-0 hover:bg-transparent after:absolute after:inset-0 after:rounded-2xl mx-0 mt-3.5 mb-1 text-md font-[650] tracking-[-0.25px] wrap-anywhere",
                list &&
                  "m-0 overflow-hidden text-ellipsis whitespace-nowrap [grid-area:title]",
              )}
            >
              {entry.title ?? entry.name}
            </button>
            <span
              className={cn(
                "text-xs font-[480] text-muted",
                list &&
                  "overflow-hidden text-ellipsis whitespace-nowrap [grid-area:publisher]",
              )}
              title={publisher(entry)}
            >
              {publisher(entry)}
            </span>
            <span
              className={cn(
                "mx-0 mt-3 mb-4.5 line-clamp-3 leading-[1.55] font-[420] wrap-anywhere whitespace-normal text-muted",
                list && "m-0 line-clamp-2 [grid-area:summary]",
              )}
            >
              {entry.description ||
                entry.reason ||
                entry.name.replace(/[-_]/g, " ")}
            </span>
            <span
              className={cn(
                line,
                "mt-auto border-t border-line pt-3.25 [&_svg]:size-3.5",
                list && "contents",
              )}
            >
              {same ? (
                <small
                  className={info}
                  title="A resource with this name is in your library"
                >
                  <Check />
                  Name in library
                </small>
              ) : entry.installs != null ? (
                <small
                  className={info}
                  title={entry.installs.toLocaleString() + " installs"}
                >
                  <Download />
                  {compact.format(entry.installs)} installs
                </small>
              ) : (
                <small className={info}>
                  {entry.topic ??
                    (skill
                      ? "GitHub"
                      : entry.url
                        ? "HTTP"
                        : "No HTTP endpoint")}
                </small>
              )}
              {!unsupported && (
                <span
                  className={cn(
                    "relative flex",
                    list && "justify-self-end [grid-area:action]",
                  )}
                >
                  <button
                    className="rounded-l-lg rounded-r-none bg-pale px-2.5 py-1.75 text-xs font-semibold text-purple hover:bg-accent hover:text-white"
                    disabled={!installTarget.group.trim()}
                    title={
                      "Install in " +
                      installTarget.group +
                      " on " +
                      installTarget.machine
                    }
                    aria-label={"Install " + (entry.title ?? entry.name)}
                    onClick={() => install(entry)}
                  >
                    Install
                  </button>
                  <CollectionChoice
                    catalog={catalog}
                    value={installTarget.group}
                    installName={entry.title ?? entry.name}
                    machine={installTarget.machine}
                    choose={(group) => install(entry, group)}
                  />
                </span>
              )}
            </span>
          </article>
        );
      })}
    </div>
  );
}
