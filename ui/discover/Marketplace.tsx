import { ArrowDownWideNarrow, Check, RefreshCw, Search } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { toggleChoice } from "../library/organization";
import { FilterMenu } from "../components/FilterMenu";
import { ViewToggle } from "../components/ViewToggle";
import { TypeFilter } from "../components/TypeFilter";
import {
  alert,
  bareInput,
  change,
  chip,
  cn,
  inputBox,
  line,
  placeholder,
} from "../components/ui";
import { type Machine } from "../lib/hosts";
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
  documentSources,
  searchPage,
  sourceNames,
  type Source,
} from "./sources";
import { useRecommendations } from "./useRecommendations";
import { kindLabels, kindOrder } from "../lib/kinds.ts";

// Discover searches these types, in the order every type filter uses.
const searchable = kindOrder.filter((k): k is EntryKind =>
  ["Skill", "MCP", "Agent", "Command", "Hook"].includes(k),
);
type NextPage = { source: Source; page: number };
const searchDelayMs = 500;

// Toggle buttons beside the type filter, sized like the filter menus.
const pill =
  "h-8.75 rounded-lg border border-line bg-surface px-2.5 py-0 text-xs font-normal text-ink hover:border-[color-mix(in_srgb,var(--line),var(--muted)_35%)] hover:bg-transparent hover:text-ink aria-pressed:border-purple aria-pressed:bg-pale aria-pressed:text-purple";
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
  catalog,
  choose,
  install,
  setUp,
  installTarget,
}: Omit<CardActions, "choose"> & {
  machine: Machine;
  choose: (entry: Entry, matches: Entry[]) => void;
}) {
  // No selection shows every kind.
  const [kinds, setKinds] = useState<EntryKind[]>([]);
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
    searchSkills: [skillsSh],
    searchSkillsMp: [skillsMp],
    searchAgentSkills: [agentSkills],
    searchTemplates: [templates],
    searchComponents: [components],
    searchMcp: [mcpEnabled],
  } = usePreferences();
  const enabled = {
    skills: skillsSh,
    skillsmp: skillsMp,
    agentskills: agentSkills,
    aitmpl: templates,
    claudeskills: components,
    mcp: mcpEnabled,
  };
  const sources = (Object.keys(sourceNames) as Source[]).filter(
    (key) => enabled[key],
  );
  const skillsEnabled = skillsSh || skillsMp || agentSkills;
  const documentsEnabled = templates || components;
  const online = sources.length > 0;
  const searched: Record<EntryKind, boolean> = {
    Skill: skillsEnabled,
    Agent: documentsEnabled,
    Command: documentsEnabled,
    Hook: templates,
    MCP: mcpEnabled,
  };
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
  const template = useRecommendations(
    machine,
    templates,
    "aitmpl",
    topics,
    refresh,
  );
  const component = useRecommendations(
    machine,
    components,
    "claudeskills",
    topics,
    refresh,
  );
  const mcp = useRecommendations(machine, mcpEnabled, "mcp", topics, refresh);
  const feeds = {
    skills,
    skillsmp: mp,
    agentskills: agent,
    aitmpl: template,
    claudeskills: component,
    mcp,
  };
  const pending = sources.some((key) => feeds[key].loading);
  const failed = sources
    .filter((key) => feeds[key].failed)
    .map((key) => sourceNames[key])
    .join(", ");
  const recommendations = useMemo(
    () =>
      recommend(
        [
          ...skills.batches,
          ...mp.batches,
          ...agent.batches,
          ...template.batches,
          ...component.batches,
          ...mcp.batches,
        ],
        inventory,
        topics,
      ),
    [
      skills.batches,
      mp.batches,
      agent.batches,
      template.batches,
      component.batches,
      mcp.batches,
      inventory,
      topics,
    ],
  );
  const filters = topics.filter((t) =>
    recommendations.some((entry) => entry.topic === t),
  );
  // Topics combine like the type filter. Choosing all of them shows everything.
  const chosen =
    filters.length > 1 ? topic.filter((t) => filters.includes(t)) : [];
  const selectedTopics = chosen.length === filters.length ? [] : chosen;
  const sourceHint = topics.length
    ? "Based on " + topics.join(" and ") + " in your library"
    : "From " + sources.map((key) => sourceNames[key]).join(", ");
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
    setKinds([]);
    setTopic([]);
    reset();
    return () => window.clearTimeout(timer.current);
  }, [skillsSh, skillsMp, agentSkills, templates, components, mcpEnabled]);
  async function search(append = false) {
    window.clearTimeout(timer.current);
    const q = query.trim();
    if (!online || q.length < 2 || loading) return;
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
    for (const [i, response] of responses.entries()) {
      const { source, page } = requests[i];
      if (response.status === "rejected") {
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
    (entry) => !kinds.length || kinds.includes(entryKind(entry)),
  );
  const visible = matching.filter(
    (entry) => !hideOwned || !owned(inventory, entry),
  );
  if (order[sort]) visible.sort(order[sort]);
  const tally = (k: EntryKind, word: string) => {
    const n = visible.filter((e) => entryKind(e) === k).length;
    return `${n} ${word}${n === 1 ? "" : "s"}`;
  };
  const shown = (Object.keys(searched) as EntryKind[]).filter(
    (k) => searched[k] && (!kinds.length || kinds.includes(k)),
  );
  // One kind needs no count beside the heading. Name its sources instead.
  const counts =
    shown.length === 1 && shown[0] !== "MCP"
      ? sources
          .filter(
            (key) =>
              key !== "mcp" &&
              documentSources.has(key) === (shown[0] !== "Skill"),
          )
          .map((key) => sourceNames[key])
          .join(", ")
      : shown
          .filter(
            (k) =>
              shown.length === 1 || visible.some((e) => entryKind(e) === k),
          )
          // The heading already counts results that are all of one kind.
          .filter((k, _, all) => all.length > 1 || k === "MCP")
          .map((k) =>
            k === "MCP"
              ? tally(k, "server") + " from MCP Registry"
              : tally(k, k.toLowerCase()),
          )
          .join(", ");

  return (
    <div>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          if (!composing.current) void search();
        }}
        className={inputBox}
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
          className={cn(bareInput, "min-w-0 flex-1 text-ellipsis")}
          type="search"
          value={query}
          disabled={!online}
          aria-label="Search marketplace online"
          enterKeyHint="search"
          placeholder={
            online
              ? "Search online for skills, agents, commands, hooks and MCP servers…"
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
      <div className="mt-3 mb-5 flex flex-wrap items-center gap-3">
        <TypeFilter
          className="basis-[220px]"
          disabled={loading}
          options={searchable.map((value) => ({
            value,
            label: kindLabels[value],
            disabled: !searched[value],
          }))}
          selected={kinds}
          onChange={(next) => setKinds(next as EntryKind[])}
        />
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
          <ViewToggle view={view} onChange={setView} />
        </div>
      </div>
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
      <div className={cn(line, "mb-2 min-h-8.5 flex-wrap")}>
        <h2 className="text-md">
          {results ? "Search results" : "Recommended for you"}
          {(results || visible.length > 0) && <em>{visible.length}</em>}
        </h2>
        {!results && filters.length > 1 ? (
          <div
            role="group"
            aria-label="Based on your library"
            className="flex flex-wrap items-center gap-1.25"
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
          <small
            title={
              "Enabled sources: " +
              sources.map((key) => sourceNames[key]).join(", ")
            }
          >
            {results ? counts : online ? sourceHint : ""}
          </small>
        )}
        {!results && online && (
          <button
            aria-label="Refresh recommendations"
            title="Refresh recommendations"
            disabled={pending}
            onClick={() => setRefresh((n) => n + 1)}
            className="ml-auto text-muted"
          >
            <RefreshCw className={cn("size-4", pending && "animate-spin")} />
          </button>
        )}
      </div>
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
      {more.length > 0 && !(kinds.length === 1 && kinds[0] === "MCP") && (
        <button
          type="button"
          className="mx-auto mt-5 text-purple"
          disabled={loading}
          onClick={() => void search(true)}
        >
          {loading ? "Loading…" : "Load more results"}{" "}
          <small>
            from{" "}
            {new Intl.ListFormat("en").format(
              more.map(({ source }) => sourceNames[source]),
            )}
          </small>
        </button>
      )}
    </div>
  );
}
