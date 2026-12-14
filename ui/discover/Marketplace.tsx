import { usePreferences, sorts } from "../settings/preferences";
import { useState } from "react";
import {
  ArrowDownWideNarrow,
  ArrowUpRight,
  Search,
  Server,
  Blocks,
  X,
  Download,
  Check,
} from "lucide-react";
import { call, type Machine } from "../lib/hosts";
import type { Resource } from "../lib/types";
import { featured, publisher, serverName, type Entry } from "./catalog";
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
const topics = [...new Set(featured.map((e) => e.topic!))].sort();
type Results = { results: Entry[] };
// Rounded toggle buttons beside the type filter.
const pill =
  "h-8.75 rounded-[20px] border border-line px-3 py-0 text-xs font-[510] text-muted hover:border-[color-mix(in_srgb,var(--line),var(--muted)_35%)] hover:bg-transparent hover:text-ink aria-pressed:border-purple aria-pressed:bg-pale aria-pressed:text-purple";
const tones: Record<string, string> = {
  Documentation:
    "bg-[#daf4ec] text-[#087467] dark:bg-[#173a37] dark:text-[#74dcc6]",
  Productivity:
    "bg-[#ffead5] text-[#984b15] dark:bg-[#42301f] dark:text-[#f5b47e]",
  Testing: "bg-[#e1edff] text-[#2e60b3] dark:bg-[#1f3050] dark:text-[#9cc0ff]",
  Design: "bg-[#fae4f2] text-[#a62f72] dark:bg-[#45223a] dark:text-[#f3a2d3]",
};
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
  items,
  choose,
}: {
  machine: Machine;
  items: Resource[];
  choose: (entry: Entry) => void;
}) {
  const [kind, setKind] = useState(kinds[0]);
  const [topic, setTopic] = useState("");
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<Entry[]>();
  const [notice, setNotice] = useState("");
  const [loading, setLoading] = useState(false);
  const {
    discoverView: [view, setView],
    sort: [sort, setSort],
    hideOwned: [hideOwned, setHideOwned],
  } = usePreferences();
  function reset() {
    setResults(undefined);
    setNotice("");
  }
  async function search() {
    const q = query.trim();
    if (q.length < 2 || loading) return;
    setLoading(true);
    setNotice("");
    setTopic("");
    const sources = [false, true];
    const responses = await Promise.allSettled(
      sources.map((mcp) =>
        call<Results>(machine, { action: "search", query: q, mcp }),
      ),
    );
    const found = new Map<string, Entry>();
    const errors: string[] = [];
    for (const [i, response] of responses.entries()) {
      if (response.status === "rejected") {
        errors.push(
          (sources[i] ? "MCP Registry" : "skills.sh") +
            " · " +
            String(response.reason),
        );
        continue;
      }
      for (const item of response.value.results) {
        const key = JSON.stringify([item.repo, item.name, item.url]);
        if (!found.has(key)) found.set(key, item);
      }
    }
    setResults(
      errors.length === sources.length ? undefined : [...found.values()],
    );
    setNotice(errors.join(" · "));
    setLoading(false);
  }
  const entries =
    results ??
    featured.filter((entry) => {
      const text = [
        entry.name,
        entry.title,
        entry.description,
        entry.topic,
        publisher(entry),
      ]
        .join(" ")
        .toLowerCase();
      return (
        (!topic || entry.topic === topic) &&
        query
          .trim()
          .toLowerCase()
          .split(/\s+/)
          .every((term) => text.includes(term))
      );
    });
  const owned = (entry: Entry) => {
    const skill = !!entry.repo;
    const name = skill ? entry.name : serverName(entry);
    return items.some(
      (i) => i.name === name && i.kind === (skill ? "Skill" : "MCP"),
    );
  };
  const matching = entries.filter(
    (entry) => kind === "All" || (kind === kinds[1]) === !!entry.repo,
  );
  const visible = matching.filter((entry) => !hideOwned || !owned(entry));
  if (order[sort]) visible.sort(order[sort]);
  const counted = visible.some((e) => e.installs != null);
  const list = view === "list";
  const info = cn(
    "flex items-center gap-1.25 text-xs",
    list && "justify-self-end whitespace-nowrap [grid-area:info]",
  );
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
          disabled={loading}
          aria-label="Search marketplace"
          placeholder="Search skills, MCP servers and publishers…"
          maxLength={96}
          onChange={(e) => {
            setQuery(e.target.value);
            reset();
          }}
        />
        <button
          className={cn(primary, "flex-none")}
          disabled={query.trim().length < 2 || loading}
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
              disabled={loading}
              onClick={() => {
                setKind(k);
              }}
            >
              {k}
            </button>
          ))}
        </div>
        {!results && (
          <div className="flex flex-wrap items-center gap-2">
            {topics.map((t) => (
              <button
                key={t}
                className={pill}
                aria-pressed={topic === t}
                disabled={loading}
                onClick={() => setTopic(topic === t ? "" : t)}
              >
                {t}
              </button>
            ))}
          </div>
        )}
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
        {(results || topic || query) && (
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
      <div className={cn(line, "mb-4")}>
        <h2 className="text-[17px]">
          {results ? "Search results" : "Featured resources"}
          <em>{visible.length}</em>
        </h2>
        <small>
          {sort === "installs" && !counted
            ? "Install counts come with online skill results"
            : results
              ? "Online results"
              : "Online search uses skills.sh and the MCP Registry"}
        </small>
        <ViewToggle view={view} onChange={setView} className="ml-auto" />
      </div>
      {!visible.length && (
        <p className={cn(change, placeholder)}>
          {hideOwned && matching.length
            ? "Everything here is already in your library."
            : results
              ? "No matching results. Try a different search."
              : "No featured matches. Search online or clear your filters."}
        </p>
      )}
      <div
        className={cn(
          "grid grid-cols-[repeat(auto-fill,minmax(min(100%,282px),1fr))] gap-4",
          list &&
            "grid-cols-[minmax(0,1fr)] gap-0 overflow-hidden rounded-2xl border border-line",
        )}
      >
        {visible.map((entry) => {
          const skill = !!entry.repo;
          const Icon = entry.icon ?? (skill ? Blocks : Server);
          const same = owned(entry);
          const unsupported = !skill && !entry.url;
          return (
            <button
              key={JSON.stringify([entry.repo, entry.name, entry.url])}
              className={cn(
                "flex min-w-0 flex-col items-stretch gap-0 rounded-2xl border border-line bg-surface p-4.5 shadow-xs enabled:hover:border-[color-mix(in_srgb,var(--line),var(--purple)_55%)] enabled:hover:bg-surface enabled:hover:shadow-[0_4px_14px_#443b9317] disabled:cursor-default disabled:opacity-80",
                list &&
                  "grid grid-cols-[36px_minmax(0,1fr)_minmax(0,2fr)_136px] items-center gap-x-4 gap-y-0.5 rounded-none border-0 border-b px-4 py-3 shadow-none [grid-template-areas:'art_title_summary_kind'_'art_publisher_summary_info'] last:border-b-0 enabled:hover:bg-bg enabled:hover:shadow-none max-[760px]:grid-cols-[36px_minmax(0,1fr)_136px] max-[760px]:[grid-template-areas:'art_title_kind'_'art_publisher_info'_'art_summary_summary']",
              )}
              disabled={unsupported}
              onClick={() => choose(entry)}
            >
              <span className={list ? "contents" : line}>
                <span
                  className={cn(
                    "grid size-10 place-items-center rounded-xl bg-skill-bg text-skill [&_svg]:size-5.75",
                    tones[
                      entry.topic ?? (skill ? "Development" : "Documentation")
                    ],
                    list && "size-9 [grid-area:art] [&_svg]:size-4.75",
                  )}
                >
                  <Icon />
                </span>
                <span
                  className={cn(
                    "rounded-sm bg-pale px-2 py-1 text-2xs font-semibold text-purple",
                    !skill && "bg-mint text-green",
                    list && "justify-self-end [grid-area:kind]",
                  )}
                >
                  {skill ? "Skill" : "MCP server"}
                </span>
              </span>
              <strong
                className={cn(
                  "mx-0 mt-3.5 mb-1 text-md font-[650] tracking-[-0.25px] wrap-anywhere",
                  list &&
                    "m-0 overflow-hidden text-ellipsis whitespace-nowrap [grid-area:title]",
                )}
              >
                {entry.title ?? entry.name}
              </strong>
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
                {entry.description || entry.name.replace(/[-_]/g, " ")}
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
                    {entry.topic ?? (entry.url ? "HTTP" : "No HTTP endpoint")}
                  </small>
                )}
                {!unsupported && (
                  <span
                    className={cn(
                      "flex items-center gap-1.25 text-xs font-semibold text-purple",
                      list && "hidden",
                    )}
                  >
                    {skill ? "View skills" : "Review"}
                    <ArrowUpRight />
                  </span>
                )}
              </span>
            </button>
          );
        })}
      </div>
    </div>
  );
}
