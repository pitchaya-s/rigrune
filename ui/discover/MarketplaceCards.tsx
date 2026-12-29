import { Check } from "lucide-react";
import { CollectionChoice } from "../components/CollectionChoice";
import { ResourceIcon } from "../components/resources/ResourceIcon";
import { resolveIcon } from "../components/resources/icons";
import { cn, line } from "../components/ui";
import type { Catalog, Snapshot } from "../lib/types";
import { usePreferences } from "../settings/preferences";
import { entryKind, kindNames, publisher, type Entry } from "./catalog";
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
  /** Asks for what a server needs before it can run. */
  setUp?: (entry: Entry) => void;
  installTarget: { group: string; machine: string };
};

export function Cards({
  entries,
  inventory,
  catalog,
  choose,
  install,
  setUp,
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
    "flex items-center gap-1.25 text-xs tabular-nums",
    list && "justify-self-end whitespace-nowrap [grid-area:info]",
  );
  return (
    <div className="@container">
      <div
        className={cn(
          "grid grid-cols-[repeat(auto-fill,minmax(min(100%,282px),1fr))] gap-4",
          list &&
            "-mx-2.5 grid-cols-[minmax(0,1fr)] gap-0 border-t border-hairline",
        )}
      >
        {entries.map((entry) => {
          const skill = !!entry.repo;
          const kind = entryKind(entry);
          const same = owned(inventory, entry);
          const art = kind === "Plugin" ? "Plugins" : kind;
          const guided = !skill && !!entry.setup && setUp;
          const unsupported = !skill && !entry.url && !guided;
          const plugin = kind === "Plugin";
          return (
            <article
              key={JSON.stringify([
                entry.repo,
                entry.name,
                entry.url,
                entry.path,
              ])}
              className={cn(
                "relative flex min-w-0 flex-col items-stretch gap-0 rounded-xl border border-line bg-surface px-4 pt-3.5 pb-3.5 hover:border-[color-mix(in_srgb,var(--line),var(--muted)_45%)] hover:bg-surface",
                list &&
                  "group/row grid grid-cols-[24px_minmax(0,1fr)_minmax(0,1.9fr)_76px_118px_90px] items-center gap-x-3.5 gap-y-0 rounded-none border-0 border-b border-hairline px-2.5 py-2.25 [grid-template-areas:'art_title_summary_kind_info_action'_'art_publisher_summary_kind_info_action'] hover:border-hairline hover:bg-bg @max-[750px]:grid-cols-[24px_minmax(0,1fr)_110px_90px] @max-[750px]:[grid-template-areas:'art_title_kind_action'_'art_publisher_info_action'_'art_summary_summary_action']",
              )}
            >
              <span className={list ? "contents" : line}>
                <ResourceIcon
                  kind={art}
                  color={same ? catalog.labels[same.id]?.icon_color : undefined}
                  icon={resolveIcon(
                    same ?? {
                      ...entry,
                      kind: art,
                      publisher: publisher(entry),
                    },
                    catalog,
                  )}
                  className={cn("-ml-1 size-7", list && "[grid-area:art]")}
                />
                <span
                  title={entry.sources?.join(", ")}
                  className={cn(
                    "text-xs text-muted",
                    list && "[grid-area:kind] @max-[750px]:justify-self-end",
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
                  ) : (
                    kindNames[kind]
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
                onClick={() => (guided || choose)(entry)}
                className={cn(
                  "block p-0 hover:bg-transparent after:absolute after:inset-0 after:rounded-xl mx-0 mt-2 mb-0.5 text-base font-medium wrap-anywhere",
                  list &&
                    "m-0 overflow-hidden text-sm text-ellipsis whitespace-nowrap [grid-area:title]",
                )}
              >
                {entry.title ?? entry.name}
              </button>
              <span
                className={cn(
                  "text-xs font-normal text-muted",
                  list &&
                    "overflow-hidden text-ellipsis whitespace-nowrap [grid-area:publisher]",
                )}
                title={publisher(entry)}
              >
                {publisher(entry)}
              </span>
              <span
                className={cn(
                  "mx-0 mt-2 mb-3.5 line-clamp-3 text-sm leading-[1.5] wrap-anywhere whitespace-normal text-muted",
                  list && "m-0 line-clamp-2 leading-[1.4] [grid-area:summary]",
                )}
              >
                {entry.description ||
                  entry.reason ||
                  entry.name.replace(/[-_]/g, " ")}
              </span>
              <span
                className={cn(
                  line,
                  "mt-auto [&_svg]:size-3.5",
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
                ) : entry.share && entry.description ? (
                  <small
                    className={cn(info, "min-w-0 max-w-full")}
                    title={entry.reason + " on GitHub"}
                  >
                    <span className="truncate">{entry.share}</span>
                  </small>
                ) : entry.installs != null ? (
                  <small
                    className={info}
                    title={entry.installs.toLocaleString() + " installs"}
                  >
                    {compact.format(entry.installs)} installs
                  </small>
                ) : (
                  <small className={info}>
                    {unsupported && "Needs manual setup"}
                  </small>
                )}
                {guided && (
                  <button
                    className={cn(
                      "relative rounded-md border border-line bg-surface px-2.5 py-1.5 text-xs text-ink hover:border-accent hover:bg-accent hover:text-white",
                      list && "justify-self-end [grid-area:action]",
                    )}
                    aria-label={"Set up " + (entry.title ?? entry.name)}
                    onClick={() => guided(entry)}
                  >
                    Set up
                  </button>
                )}
                {plugin && (
                  <button
                    className={cn(
                      "relative rounded-md border border-line bg-surface px-2.5 py-1.5 text-xs text-ink hover:border-accent hover:bg-accent hover:text-white",
                      list && "justify-self-end [grid-area:action]",
                    )}
                    aria-label={"Open " + (entry.title ?? entry.name)}
                    title="Choose what to install from this plugin"
                    onClick={() => choose(entry)}
                  >
                    Open
                  </button>
                )}
                {!unsupported && !guided && !plugin && (
                  <span
                    className={cn(
                      "relative flex",
                      list && "justify-self-end [grid-area:action]",
                    )}
                  >
                    <button
                      className="rounded-l-md rounded-r-none border border-r-0 border-line bg-surface px-2.5 py-1.5 text-xs text-ink hover:border-accent hover:bg-accent hover:text-white"
                      title={
                        "Install" +
                        (installTarget.group
                          ? " in " + installTarget.group
                          : "") +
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
    </div>
  );
}
