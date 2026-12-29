import { ArrowDownWideNarrow, Check, RefreshCw, Search } from "lucide-react";
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { toggleChoice } from "../library/organization";
import { Count } from "../components/Count";
import { FilterMenu } from "../components/FilterMenu";
import { searchBox } from "../components/SearchBox";
import { ViewToggle } from "../components/ViewToggle";
import { PageHeader } from "../components/WorkspacePanels";
import {
  alert,
  bareInput,
  change,
  chip,
  cn,
  headerButton,
  placeholder,
  toolbar,
} from "../components/ui";
import { type Machine } from "../lib/hosts";
import type { Snapshot } from "../lib/types";
import { sorts, usePreferences } from "../settings/preferences";
import { Cards, type CardActions } from "./MarketplaceCards";
import {
  entryKind,
  mergeResults,
  publisher,
  type Entry,
  type EntryKind,
} from "./catalog";
import { interests, owned, recommend } from "./recommendations";
import {
  allSources,
  searchPage,
  sourceKinds,
  sourceNames,
  unknownSource,
  type Source,
} from "./sources";
import { useChoices, useFeeds } from "./useRecommendations";

/** The topic of what public projects like yours choose. */
const yours = "your projects";

/** What Discover searches for, in the order every type filter uses. */
export const searchable: Record<EntryKind, string> = {
  Skill: "Skills",
  MCP: "MCP servers",
  Agent: "Agents",
  Command: "Commands",
  Hook: "Hooks",
  Plugin: "Plugins",
};
const kindsInOrder = Object.keys(searchable) as EntryKind[];
/** Names a few sources, or says how many there are. */
const listed = (sources: Source[]) =>
  sources.length > 3
    ? sources.length + " sources"
    : new Intl.ListFormat("en").format(sources.map((key) => sourceNames[key]));
type NextPage = { source: Source; page: number };
const searchDelayMs = 500;

// Reads like the filters beside it, and stays filled while it is on.
const quiet =
  "h-8.5 gap-1.5 rounded-md border-0 bg-transparent px-2.25 text-sm font-medium whitespace-nowrap text-ink hover:bg-bg aria-pressed:bg-selected";
const topicChip = cn(
  chip,
  "min-h-0 aria-pressed:bg-pale aria-pressed:text-purple",
);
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
  used,
  catalog,
  choose,
  install,
  setUp,
  installTarget,
  asked,
  kind,
  showAll,
  messages,
}: Omit<CardActions, "choose"> & {
  machine: Machine;
  /** What harnesses load. */
  used: Snapshot["inventory"];
  /** Shows only this type, chosen in the sidebar. */
  kind?: EntryKind;
  /** Goes back to every type. */
  showAll: () => void;
  /** What happened to the last thing that was installed. */
  messages: ReactNode;
  /** A search that another page asked for. */
  asked?: { query: string };
  choose: (entry: Entry, matches: Entry[]) => void;
}) {
  const [refresh, setRefresh] = useState(0);
  const [topic, setTopic] = useState<string[]>([]);
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<Entry[]>();
  const [more, setMore] = useState<NextPage[]>([]);
  const [notice, setNotice] = useState("");
  const [loading, setLoading] = useState(false);
  const request = useRef(0);
  const timer = useRef<number | undefined>(undefined);
  const composing = useRef(false);
  const {
    discoverView: [view, setView],
    sort: [sort, setSort],
    hideOwned: [hideOwned, setHideOwned],
    searchSources,
  } = usePreferences();
  const enabled = Object.fromEntries(
    allSources.map((key) => [key, searchSources[key][0]]),
  ) as Record<Source, boolean>;
  const sources = allSources.filter((key) => enabled[key]);
  const listing = (kind: EntryKind) =>
    sources.filter((key) => sourceKinds[key].includes(kind));
  const online = sources.length > 0;
  const topics = useMemo(() => interests(used, catalog), [used, catalog]);
  const feeds = useFeeds(machine, enabled, topics, refresh);
  const pending = sources.some((key) => feeds[key].loading);
  const failed = sources
    .filter((key) => feeds[key].failed)
    .map((key) => sourceNames[key])
    .join(", ");
  const batches = allSources.map((key) => feeds[key].batches);
  const choices = useChoices(machine, inventory, refresh);
  const recommendations = useMemo(() => {
    // Without a source, Discover offers nothing.
    const popular = (online ? choices : [])
      .filter((entry) => !owned(inventory, entry))
      .map((entry) => ({ ...entry, topic: yours }));
    const same = (a: Entry, b: Entry) =>
      a.name === b.name && a.repo?.toLowerCase() === b.repo?.toLowerCase();
    const rest = recommend(batches.flat(), inventory, topics, used);
    return [
      ...popular,
      ...rest.filter((entry) => !popular.some((one) => same(one, entry))),
    ];
  }, [online, choices, ...batches, inventory, topics, used]);
  const filters = [yours, ...topics].filter((t) =>
    recommendations.some((entry) => entry.topic === t),
  );
  // Topics combine like the type filter. Choosing all of them shows everything.
  const chosen =
    filters.length > 1 ? topic.filter((t) => filters.includes(t)) : [];
  const selectedTopics = chosen.length === filters.length ? [] : chosen;
  const sourceHint = topics.length
    ? "Based on " + topics.join(" and ") + " in what you use"
    : filters.length
      ? "Based on " + yours
      : "From " + listed(sources);
  function scheduleSearch(input: HTMLInputElement) {
    window.clearTimeout(timer.current);
    if (composing.current || !online || input.value.trim().length < 2) return;
    timer.current = window.setTimeout(() => {
      // Discover remains mounted while other pages are open.
      if (input.getClientRects().length && !input.matches(":disabled"))
        input.form?.requestSubmit();
    }, searchDelayMs);
  }
  function reset() {
    window.clearTimeout(timer.current);
    request.current++;
    setLoading(false);
    setResults(undefined);
    setMore([]);
    setNotice("");
  }
  useEffect(() => {
    // Settings can change while a search is still running on a remote host.
    showAll();
    setTopic([]);
    reset();
    return () => window.clearTimeout(timer.current);
  }, [sources.join()]);
  useEffect(() => {
    if (!asked) return;
    setQuery(asked.query);
    showAll();
    reset();
    void search(false, asked.query);
  }, [asked]);
  async function search(append = false, asked?: string) {
    window.clearTimeout(timer.current);
    const q = (asked ?? query).trim();
    if (!online || q.length < 2 || (loading && !asked)) return;
    const id = ++request.current;
    const requests = append
      ? more
      : sources.map((source) => ({ source, page: 0 }));
    setLoading(true);
    setTopic([]);
    setNotice("");
    const responses = await Promise.allSettled(
      requests.map(({ source, page }) => searchPage(machine, source, q, page)),
    );
    if (request.current !== id) return;
    const next: NextPage[] = [];
    const pages: Entry[][] = [];
    const errors: string[] = [];
    const unknown: Source[] = [];
    for (const [i, response] of responses.entries()) {
      const { source, page } = requests[i];
      if (response.status === "rejected") {
        if (unknownSource(response.reason)) {
          unknown.push(source);
          continue;
        }
        errors.push(
          "Couldn’t search " +
            sourceNames[source] +
            ": " +
            String(response.reason).replace(/^(Error: )+/, ""),
        );
        if (append) next.push(requests[i]);
        continue;
      }
      pages.push(response.value.results);
      if (response.value.more) next.push({ source, page: page + 1 });
    }
    if (unknown.length)
      errors.push(
        `Update RigRune on this machine to search ${listed(unknown)}.`,
      );
    setResults(
      append || pages.length
        ? mergeResults(append ? (results ?? []) : [], pages)
        : undefined,
    );
    setMore(next);
    setNotice(
      errors.join("\n") +
        (errors.length && pages.length
          ? "\nResults from the other sources are below."
          : ""),
    );
    setLoading(false);
  }
  const entries =
    results ??
    recommendations.filter((entry) => {
      if (selectedTopics.length && !selectedTopics.includes(entry.topic ?? ""))
        return false;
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
    (entry) => !kind || kind === entryKind(entry),
  );
  const visible = matching.filter(
    (entry) => !hideOwned || !owned(inventory, entry),
  );
  if (order[sort]) visible.sort(order[sort]);
  const tally = (k: EntryKind, word: string) => {
    const n = visible.filter((e) => entryKind(e) === k).length;
    return `${n} ${word}${n === 1 ? "" : "s"}`;
  };
  const shown = kindsInOrder.filter(
    (k) => listing(k).length && (!kind || kind === k),
  );
  // One kind needs no count of its own. Name its sources instead.
  const counts =
    shown.length === 1
      ? "From " + listed(listing(shown[0]))
      : shown
          .filter((k) => visible.some((e) => entryKind(e) === k))
          .map((k) => tally(k, k === "MCP" ? "server" : k.toLowerCase()))
          .join(", ");

  const further = more.filter(
    ({ source }) => !kind || sourceKinds[source].includes(kind),
  );
  const what = kind ? searchable[kind] : "skills, servers, agents and more";
  const about = results ? counts : online ? sourceHint : "";

  return (
    <div>
      <PageHeader
        scrolls
        title={kind ? searchable[kind] : results ? "Search results" : "For you"}
        beside={
          (results || visible.length > 0) && (
            <Count total={visible.length} noun="result" />
          )
        }
        below={
          <>
            <div className={toolbar}>
              <form
                onSubmit={(e) => {
                  e.preventDefault();
                  if (!composing.current) void search();
                }}
                className={cn(searchBox, "max-w-110")}
              >
                {loading ? (
                  <RefreshCw
                    className="animate-spin"
                    role="status"
                    aria-label="Searching online"
                  />
                ) : (
                  <Search />
                )}
                <input
                  className={cn(bareInput, "min-w-0 flex-1 py-1 text-ellipsis")}
                  type="search"
                  value={query}
                  disabled={!online}
                  aria-label="Search marketplace online"
                  enterKeyHint="search"
                  placeholder={
                    online
                      ? `Search online for ${kind === "MCP" ? what : what.toLowerCase()}`
                      : "Online search is off"
                  }
                  maxLength={96}
                  onCompositionStart={() => {
                    composing.current = true;
                    window.clearTimeout(timer.current);
                  }}
                  onCompositionEnd={(e) => {
                    composing.current = false;
                    scheduleSearch(e.currentTarget);
                  }}
                  onChange={(e) => {
                    setQuery(e.target.value);
                    reset();
                    scheduleSearch(e.currentTarget);
                  }}
                />
                {online && !loading && !results && query.trim().length >= 2 && (
                  <kbd>Enter</kbd>
                )}
              </form>
              <button
                className={quiet}
                aria-pressed={hideOwned}
                disabled={loading}
                title="Hide entries whose name matches a resource in your library"
                onClick={() => setHideOwned(!hideOwned)}
              >
                {hideOwned && <Check className="size-3.5" />}
                Hide in library
              </button>
              <div className="ml-auto flex items-center gap-1">
                <FilterMenu
                  icon={ArrowDownWideNarrow}
                  label="Sort by"
                  value={sort}
                  disabled={loading}
                  options={sorts}
                  onChange={setSort}
                />
                <ViewToggle view={view} onChange={setView} />
              </div>
            </div>
            {messages}
          </>
        }
      >
        {!results && online && (
          <button
            aria-label="Refresh recommendations"
            title="Refresh recommendations"
            disabled={pending}
            onClick={() => setRefresh((n) => n + 1)}
            className={headerButton}
          >
            <RefreshCw className={cn(pending && "animate-spin")} />
          </button>
        )}
      </PageHeader>
      {notice && (
        <p className={cn(alert, "whitespace-pre-line")} role="alert">
          {notice}
        </p>
      )}
      {!results && failed && !notice && (
        <p role="alert" className={alert}>
          Couldn’t load recommendations from {failed}.
        </p>
      )}
      {!results && filters.length > 1 ? (
        <div
          role="group"
          aria-label="Based on"
          className="mb-3 flex flex-wrap items-center gap-1.25"
        >
          <small className="mr-0.5">Based on</small>
          {filters.map((t) => (
            <button
              key={t}
              className={topicChip}
              aria-pressed={selectedTopics.includes(t)}
              disabled={loading}
              onClick={() => setTopic(toggleChoice(selectedTopics, t))}
            >
              {t}
            </button>
          ))}
        </div>
      ) : (
        about && (
          <p className="mt-0 mb-3">
            <small
              title={
                "Enabled sources: " +
                sources.map((key) => sourceNames[key]).join(", ")
              }
            >
              {about}
            </small>
          </p>
        )
      )}
      {!visible.length && (
        <p className={cn(change, placeholder)} role="status">
          {!online
            ? "Enable a search source in Settings → Workspace to get recommendations and search online."
            : loading || (!results && pending)
              ? "Finding matches…"
              : query.trim().length === 1
                ? "Type at least two characters to search online."
                : hideOwned && matching.length
                  ? "Everything here is already in your library."
                  : results
                    ? "No matching results. Try a different search."
                    : query
                      ? "No matching recommendations."
                      : "No new recommendations. Try an online search or refresh."}
        </p>
      )}
      <Cards
        entries={visible}
        inventory={inventory}
        catalog={catalog}
        choose={(entry) => choose(entry, entries)}
        install={install}
        setUp={setUp}
        installTarget={installTarget}
      />
      {further.length > 0 && (
        <button
          type="button"
          className="mx-auto mt-5 text-purple"
          disabled={loading}
          onClick={() => void search(true)}
        >
          {loading ? "Loading…" : "Load more results"}{" "}
          <small>from {listed(further.map(({ source }) => source))}</small>
        </button>
      )}
    </div>
  );
}
