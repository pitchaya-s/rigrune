import { CollectionChoice } from "../components/CollectionChoice";
import { ResourceIcon } from "../components/resources/ResourceIcon";
import { resolveIcon } from "../components/resources/icons";
import { usePreferences, sorts } from "../settings/preferences";
import { useEffect, useMemo, useRef, useState } from "react";
import {
  ArrowDownWideNarrow,
  Search,
  X,
  Download,
  Check,
  RefreshCw,
} from "lucide-react";
import { type Machine } from "../lib/hosts";
import type { Catalog, Snapshot } from "../lib/types";
import { interests, owned, recommend } from "./recommendations";
import { useRecommendations } from "./useRecommendations";
import { searchPage, sourceNames, type Source } from "./sources";
import { mergeResults, publisher, type Entry } from "./catalog";
import { FilterMenu } from "../components/FilterMenu";
import { ViewToggle } from "../components/ViewToggle";
import {
  alert,
  change,
  cn,
  line,
  placeholder,
  primary,
  seg,
  segButton,
} from "../components/ui";

const kinds = ["All", "Skills", "MCP servers"];
type NextPage = { source: Source; page: number };
// Rounded toggle buttons beside the type filter.
const pill =
  "h-8.75 rounded-[20px] border border-line px-3 py-0 text-xs font-[510] text-muted hover:border-[color-mix(in_srgb,var(--line),var(--muted)_35%)] hover:bg-transparent hover:text-ink aria-pressed:border-purple aria-pressed:bg-pale aria-pressed:text-purple";
const compact = new Intl.NumberFormat(undefined, {
  notation: "compact",
  maximumFractionDigits: 1,
});
const title = (e: Entry) => (e.title ?? e.name).toLowerCase();
const order: Record<string, (a: Entry, b: Entry) => number> = {
  installs: (a, b) =>
    (b.installs ?? -1) - (a.installs ?? -1) || title(a).localeCompare(title(b)),
  name: (a, b) => title(a).localeCompare(title(b)),
  publisher: (a, b) =>
    publisher(a).localeCompare(publisher(b)) ||
    title(a).localeCompare(title(b)),
};

export function Marketplace({
  machine,
  inventory,
  catalog,
  choose,
  install,
  installTarget,
}: Omit<CardActions, "choose"> & {
  machine: Machine;
  choose: (entry: Entry, matches: Entry[]) => void;
}) {
  const [kind, setKind] = useState(kinds[0]);
  const [refresh, setRefresh] = useState(0);
  const [topic, setTopic] = useState("");
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<Entry[]>();
  const [more, setMore] = useState<NextPage[]>([]);
  const [notice, setNotice] = useState("");
  const [loading, setLoading] = useState(false);
  const request = useRef(0);
  const {
    discoverView: [view, setView],
    sort: [sort, setSort],
    hideOwned: [hideOwned, setHideOwned],
    searchSkills: [skillsSh],
    searchSkillsMp: [skillsMp],
    searchAgentSkills: [agentSkills],
    searchMcp: [mcpEnabled],
  } = usePreferences();
  const enabled = {
    skills: skillsSh,
    skillsmp: skillsMp,
    agentskills: agentSkills,
    mcp: mcpEnabled,
  };
  const sources = (Object.keys(sourceNames) as Source[]).filter(
    (key) => enabled[key],
  );
  const skillsEnabled = skillsSh || skillsMp || agentSkills;
  const online = sources.length > 0;
  const disabledKind = (value: string) =>
    (value === kinds[1] && !skillsEnabled) ||
    (value === kinds[2] && !mcpEnabled);
  const topics = useMemo(
    () => interests(inventory, catalog),
    [inventory, catalog],
  );
  const skills = useRecommendations(
    machine,
    skillsSh,
    "skills",
    topics,
    refresh,
  );
  const mp = useRecommendations(machine, skillsMp, "skillsmp", topics, refresh);
  const agent = useRecommendations(
    machine,
    agentSkills,
    "agentskills",
    topics,
    refresh,
  );
  const mcp = useRecommendations(machine, mcpEnabled, "mcp", topics, refresh);
  const feeds = { skills, skillsmp: mp, agentskills: agent, mcp };
  const pending = sources.some((key) => feeds[key].loading);
  const failed = sources
    .filter((key) => feeds[key].failed)
    .map((key) => sourceNames[key])
    .join(", ");
  const recommendations = useMemo(
    () =>
      recommend(
        [...skills.batches, ...mp.batches, ...agent.batches, ...mcp.batches],
        inventory,
        topics,
      ),
    [skills.batches, mp.batches, agent.batches, mcp.batches, inventory, topics],
  );
  const filters = topics.filter((t) =>
    recommendations.some((entry) => entry.topic === t),
  );
  const selectedTopic =
    filters.length > 1 && filters.includes(topic) ? topic : "";
  const sourceHint = topics.length
    ? "Based on " + topics.join(" and ") + " in your library"
    : "From " + sources.map((key) => sourceNames[key]).join(", ");
  function reset() {
    setResults(undefined);
    setMore([]);
    setNotice("");
  }
  useEffect(() => {
    // Settings can change while a search is still running on a remote host.
    request.current++;
    setKind(kinds[0]);
    setTopic("");
    reset();
    setLoading(false);
  }, [skillsSh, skillsMp, agentSkills, mcpEnabled]);
  async function search(append = false) {
    const q = query.trim();
    if (!online || q.length < 2 || loading) return;
    const id = ++request.current;
    const requests = append
      ? more
      : sources.map((source) => ({ source, page: 0 }));
    setLoading(true);
    setTopic("");
    setNotice("");
    const responses = await Promise.allSettled(
      requests.map(({ source, page }) => searchPage(machine, source, q, page)),
    );
    if (request.current !== id) return;
    const next: NextPage[] = [];
    const pages: Entry[][] = [];
    const errors: string[] = [];
    for (const [i, response] of responses.entries()) {
      const { source, page } = requests[i];
      if (response.status === "rejected") {
        errors.push(
          sourceNames[source] +
            " · " +
            String(response.reason).replace(/^(Error: )+/, ""),
        );
        if (append) next.push(requests[i]);
        continue;
      }
      pages.push(response.value.results);
      if (response.value.more) next.push({ source, page: page + 1 });
    }
    setResults(
      append || pages.length
        ? mergeResults(append ? (results ?? []) : [], pages)
        : undefined,
    );
    setMore(next);
    setNotice(errors.join(" · "));
    setLoading(false);
  }
  const entries =
    results ??
    recommendations.filter((entry) => {
      if (selectedTopic && entry.topic !== selectedTopic) return false;
      const text = [
        entry.name,
        entry.title,
        entry.description,
        entry.topic,
        publisher(entry),
      ]
        .join(" ")
        .toLowerCase();
      return query
        .trim()
        .toLowerCase()
        .split(/\s+/)
        .every((term) => text.includes(term));
    });
  const matching = entries.filter(
    (entry) => kind === "All" || (kind === kinds[1]) === !!entry.repo,
  );
  const visible = matching.filter(
    (entry) => !hideOwned || !owned(inventory, entry),
  );
  if (order[sort]) visible.sort(order[sort]);
  const skillCount = visible.filter((e) => e.repo).length;
  const servers = visible.length - skillCount;
  const counts = [
    skillsEnabled &&
      kind !== kinds[2] &&
      (kind === kinds[1] || !mcpEnabled
        ? sources
            .filter((key) => key !== "mcp")
            .map((key) => sourceNames[key])
            .join(" · ")
        : `${skillCount} skill${skillCount === 1 ? "" : "s"}`),
    mcpEnabled &&
      kind !== kinds[1] &&
      `MCP Registry · ${servers} server${servers === 1 ? "" : "s"}`,
  ]
    .filter(Boolean)
    .join("  /  ");

  return (
    <div>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void search();
        }}
        className="flex items-center gap-3 rounded-2xl border border-line bg-surface py-1.75 pr-2 pl-4.25 shadow-[0_2px_7px_#1d204009] focus-within:border-purple"
      >
        <Search className="size-5 text-muted" />
        <input
          className="border-0 bg-transparent px-0 py-1.5 text-md outline-none"
          type="search"
          value={query}
          disabled={loading || !online}
          aria-label="Search marketplace"
          placeholder={
            online
              ? "Search skills, MCP servers and publishers…"
              : "Online search is off"
          }
          maxLength={96}
          onChange={(e) => {
            setQuery(e.target.value);
            reset();
          }}
        />
        <button
          className={cn(primary, "flex-none")}
          disabled={!online || query.trim().length < 2 || loading}
        >
          {loading ? "Searching…" : "Search online"}
        </button>
      </form>
      <div className="mt-4 mb-6.5 flex flex-wrap items-center gap-3">
        <div className={cn(seg, "shrink-0")}>
          {kinds.map((k) => (
            <button
              key={k}
              className={segButton}
              aria-pressed={kind === k}
              disabled={loading || disabledKind(k)}
              onClick={() => {
                setKind(k);
              }}
            >
              {k}
            </button>
          ))}
        </div>
        {!results &&
          filters.length > 1 &&
          filters.map((t) => (
            <button
              key={t}
              className={cn(pill, "capitalize")}
              aria-pressed={selectedTopic === t}
              disabled={loading}
              onClick={() => setTopic(t === selectedTopic ? "" : t)}
            >
              {t}
            </button>
          ))}
        <div className="order-2 ml-auto flex items-center gap-2">
          <button
            className={cn(pill, "gap-1.5 whitespace-nowrap [&_svg]:size-3.5")}
            aria-pressed={hideOwned}
            disabled={loading}
            title="Hide entries whose name matches a resource in your library"
            onClick={() => setHideOwned(!hideOwned)}
          >
            {hideOwned && <Check />}
            Hide in library
          </button>
          <FilterMenu
            icon={ArrowDownWideNarrow}
            label="Sort by"
            value={sort}
            disabled={loading}
            options={sorts}
            onChange={setSort}
          />
        </div>
        {(results || selectedTopic || query) && (
          <button
            disabled={loading}
            className="text-xs font-[510] text-muted"
            onClick={() => {
              reset();
              setQuery("");
              setTopic("");
              setKind("All");
            }}
          >
            <X />
            Clear
          </button>
        )}
      </div>
      {notice && (
        <p className={alert} role="alert">
          {notice}
        </p>
      )}
      {!results && failed && !notice && (
        <p role="alert" className={alert}>
          Couldn’t load recommendations from {failed}.
        </p>
      )}
      <div className={cn(line, "mb-4 flex-wrap")}>
        <h2 className="text-[17px]">
          {results ? "Search results" : "Recommended for you"}
          {(results || visible.length > 0) && <em>{visible.length}</em>}
        </h2>
        <small
          title={
            "Enabled sources · " +
            sources.map((key) => sourceNames[key]).join(", ")
          }
        >
          {results ? counts : online ? sourceHint : ""}
        </small>
        <div className="ml-auto flex items-center gap-2">
          {!results && online && (
            <button
              aria-label="Refresh recommendations"
              title="Refresh recommendations"
              disabled={pending}
              onClick={() => setRefresh((n) => n + 1)}
              className="text-muted"
            >
              <RefreshCw className={cn("size-4", pending && "animate-spin")} />
            </button>
          )}
          <ViewToggle view={view} onChange={setView} />
        </div>
      </div>
      {!visible.length && (
        <p className={cn(change, placeholder)} role="status">
          {!online
            ? "Enable a search source in Settings → Workspace to get recommendations and search online."
            : loading || (!results && pending)
              ? "Finding matches…"
              : hideOwned && matching.length
                ? "Everything here is already in your library."
                : results
                  ? "No matching results. Try a different search."
                  : query
                    ? "No matching recommendations. Search online or clear your filters."
                    : "No new recommendations. Try an online search or refresh."}
        </p>
      )}
      <Cards
        entries={visible}
        inventory={inventory}
        catalog={catalog}
        choose={(entry) => choose(entry, entries)}
        install={install}
        installTarget={installTarget}
      />
      {more.length > 0 && kind !== kinds[2] && (
        <button
          type="button"
          className="mx-auto mt-5 text-purple"
          disabled={loading}
          onClick={() => void search(true)}
        >
          {loading ? "Loading…" : "Load more skills"}{" "}
          <small>
            {more.map(({ source }) => sourceNames[source]).join(" · ")}
          </small>
        </button>
      )}
    </div>
  );
}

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
