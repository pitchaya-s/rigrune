import { RefreshCw, Search, Sparkles } from "lucide-react";
import {
  useDeferredValue,
  useMemo,
  useState,
  type MouseEvent,
  type ReactNode,
} from "react";
import {
  anchorOf,
  ContextMenu,
  type MenuAnchor,
  type MenuItem,
} from "../components/ContextMenu";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import { resolveIcon } from "../components/resources/icons";
import { MemberIcon, ResourceIcon } from "../components/resources/ResourceIcon";
import {
  alert,
  change,
  cn,
  option,
  outline,
  placeholder,
  seg,
  segButton,
} from "../components/ui";
import { publisher, type Entry } from "../discover/catalog";
import { entryOf, popularity, varied, type Choice } from "../discover/choices";
import {
  folderOf,
  leafOf,
  sortCollections,
  type CollectionSort,
} from "../lib/collections";
import { displayName, kindName } from "../lib/kinds";
import { toggle, type Catalog, type Target } from "../lib/types";
import { tokenCount, type Activity } from "../library/activity";
import { usePreferences } from "../settings/preferences";
import { AskDialog } from "./AskDialog";
import { stages } from "./Cell";
import {
  CollectionRow,
  ShelfContext,
  socketsWidth,
  type Shelf,
} from "./CollectionRow";
import { missing, placeKey, type Place } from "./DeploymentLocations";
import { findCollections } from "./find";
import { itemsOf, type Looks } from "./looks";
import { nameOf } from "./Places";
import { rowKey, type Row, type Station } from "./stations";
import {
  evidence,
  levels,
  useAsk,
  useSuggestions,
  useWeights,
  type Best,
  type Suggestion,
} from "./suggestions";
import { membership, refresh, removal } from "./updates";

const list = new Intl.ListFormat("en");
/** How many results of a search show at first. */
const first = 40;
/** How many things that the library lacks show at first. */
const few = 5;
/** How many single resources show at first. */
const ten = 10;
/** Tokens that Claude Code has at most for the names and descriptions of
 * skills. It's 1% of the model's context. */
const room = 10_000;

/** What someone chose for places and didn't deploy yet. The page keeps it
 * while a review takes the place of the list. */
export function useListState() {
  const [harnesses, setHarnesses] = useState<Record<string, string[]>>({});
  const [left, setLeft] = useState<Record<string, string[]>>({});
  const [opened, setOpened] = useState<string[]>([]);
  return { harnesses, setHarnesses, left, setLeft, opened, setOpened };
}

/** Everything about one place: what it has, what suits it, and the library to
 * add more from. */
export function PlaceList({
  place,
  state,
  looks: { look },
  draft,
  setDraft,
  visible,
  query,
  sort,
  activity,
  initial,
  show,
  find,
  open,
  openCollection,
}: {
  place: Place;
  state: ReturnType<typeof useListState>;
  looks: Looks;
  draft: Record<string, Row>;
  setDraft: (
    change: (prev: Record<string, Row>) => Record<string, Row>,
  ) => void;
  /** The harnesses that people didn't hide. */
  visible: { name: string }[];
  query: string;
  sort: CollectionSort;
  activity?: Activity;
  initial: string;
  /** Opens another place. */
  show: (key: string) => void;
  /** Searches Discover for something the library doesn't have, or opens it. */
  find: (query: string, entry?: Entry) => void;
  open: (station: Station, target: Target) => void;
  openCollection: (group: string) => void;
}) {
  const { station, project } = place;
  const { machine, data } = station;
  const { catalog, memberships } = data;
  const { harnesses, setHarnesses, left, setLeft, opened, setOpened } = state;
  const gone = missing(place);
  const {
    suggestionLevel: [level, setLevel],
  } = usePreferences();
  const { found, reading, error } = useSuggestions(place, level, gone);
  const { asked, ask, stop } = useAsk(place);
  const [menu, setMenu] = useState<MenuAnchor & { group: string }>();
  const [limit, setLimit] = useState(first);
  const [more, setMore] = useState(false);
  const [asking, setAsking] = useState(false);
  const items = itemsOf(data);
  const name = nameOf(place);
  const title = project ? "Suggested for this project" : "Suggested for Home";
  const home: Place = {
    station,
    project: null,
    key: placeKey(machine, null),
  };

  const names = visible.map((h) => h.name);
  const assigned = data.assignments.filter((a) =>
    names.includes(a.target.harness),
  );
  const here = assigned.filter((a) => a.target.project === project);
  const staged = Object.values(draft).filter(
    (r) =>
      r.target.project === project &&
      placeKey(r.station.machine, project) === place.key,
  );
  const used = (rows: { target: Target }[]) =>
    names.filter((h) => rows.some((r) => r.target.harness === h));
  // What people use here, then anywhere, then what is set up on the machine.
  const usual = [
    used(here),
    names.filter((h) => found?.harnesses.includes(h)),
    used(assigned),
    names.filter((h) => data.guide?.ready.includes(h)),
    names,
  ].find((some) => some.length)!;
  const chosen = harnesses[place.key] ?? usual;
  const columns = names.filter(
    (h) => chosen.includes(h) || used([...here, ...staged]).includes(h),
  );

  const { shelf, inside } = useMemo(() => {
    const shelf = sortCollections({ catalog, memberships }, sort, activity);
    const inside = new Map<string, string[]>();
    for (const group of shelf) {
      const folder = folderOf(group);
      inside.set(folder, [...(inside.get(folder) ?? []), group]);
    }
    return { shelf, inside };
  }, [catalog, memberships, sort, activity]);
  const words = useDeferredValue(query.trim());
  const hits = useMemo(
    () => findCollections(shelf, memberships, items, words),
    [shelf, memberships, items, words],
  );

  const groupsOf = (rows: { target: Target }[]) =>
    new Set(rows.map((r) => r.target.group));
  const deployed = groupsOf(here);
  const offered = ({ group }: Suggestion) =>
    !deployed.has(group) &&
    memberships[group] &&
    !(
      columns.length &&
      columns.every((h) =>
        ["Provided", "There"].includes(look(place, group, h).mark),
      )
    );
  const suggested = [...(found?.collections ?? []), ...(found?.more ?? [])];
  const best = (found?.best ?? []).filter(
    ({ id, group }) => items.has(id) && memberships[group]?.[id],
  );
  const wish = asked?.answer?.prompt;
  const extra = (asked?.answer?.picks ?? [])
    .filter(({ id, group }) => items.has(id) && memberships[group]?.[id])
    .filter(
      // What someone asked for shows even if it's suggested anyway.
      ({ id }) => wish || !best.some((one) => one.id === id),
    )
    .map((pick): Best => ({ ...pick, reason: null }));
  const alone = new Set([...best, ...extra].map(({ id }) => id));
  // One that only has what shows by itself says nothing new.
  const fits = suggested.filter(
    (fit) => offered(fit) && !fit.only?.every((id) => alone.has(id)),
  );
  const fitting = (group: string) => {
    const fit = suggested.find((one) => one.group === group);
    return fit && (fit.only ?? Object.keys(memberships[group] ?? {}));
  };
  const suits = new Set(fits.map((fit) => fit.group));
  /** What a harness gets from a collection, or what it has `now`, before the
   * staged changes. */
  const holds = (at: Place, group: string, harness: string, now = false) => {
    const { active, staged, exclude } = look(at, group, harness);
    if (!active && (now || !staged)) return [];
    if (staged === "disable" && !now) return [];
    const { members, excluded } = membership(memberships, group, active);
    const without = new Set((!now && exclude) || excluded);
    return members.filter((id) => !without.has(id));
  };
  /** Everything that a collection brings here, also what isn't deployed yet. */
  const brings = (group: string) =>
    new Set(columns.flatMap((h) => holds(place, group, h)));
  const coming = new Map(
    [...groupsOf([...here, ...staged])].map((g) => [g, brings(g)]),
  );
  // A suggestion stays where it is when someone adds it.
  const mine = shelf.filter(
    (g) =>
      deployed.has(g) ||
      (coming.has(g) &&
        !suits.has(g) &&
        ![...coming.get(g)!].every((id) => alone.has(id))),
  );
  const fromHome = project ? groupsOf(assigned.filter(atHome)) : new Set("");
  function atHome({ target }: { target: Target }) {
    return target.project === null && columns.includes(target.harness);
  }

  // What shows above isn't repeated, unless it is a folder to look into.
  const top = [
    ...(catalog.pinned ?? []).filter((g) => memberships[g]),
    ...(inside.get("") ?? []).filter((g) => !catalog.pinned?.includes(g)),
  ].filter((g) => inside.has(g) || !(mine.includes(g) || suits.has(g)));
  const results = hits.slice(0, limit);
  const rows = words ? results.map((hit) => hit.group) : top;
  const folders = opened.map((id) => id.slice(id.indexOf(":") + 1));
  const tokens = useWeights(station, [
    ...new Set([
      ...mine,
      ...suits,
      ...coming.keys(),
      ...fromHome,
      ...best.map((one) => one.group),
      ...extra.map((one) => one.group),
      ...rows,
      ...folders.flatMap((g) => inside.get(g) ?? []),
    ]),
  ]);
  const loads = (harness: string, now?: boolean) =>
    new Set([
      ...[...coming.keys()].flatMap((g) => holds(place, g, harness, now)),
      ...[...fromHome].flatMap((g) => holds(home, g, harness, now)),
    ]);
  const weigh = (ids: Iterable<string>, harness: string) => {
    let sum = 0;
    for (const id of ids) sum += tokens[id]?.[harness] ?? 0;
    return sum;
  };
  const totals = columns
    .map((harness) => {
      const ids = loads(harness);
      const sum = weigh(ids, harness);
      const skills = [...ids].filter((id) => items.get(id)?.kind === "Skill");
      return {
        harness,
        sum,
        more: sum - weigh(loads(harness, true), harness),
        crowded: harness === "Claude Code" && weigh(skills, harness) > room,
      };
    })
    .filter(({ sum, more }) => sum || more);

  type Rows = Record<string, Row>;
  /** Stages a collection for harnesses that don't have it. */
  const put = (next: Rows, group: string, to: string[], exclude?: string[]) => {
    for (const harness of to) {
      const found = look(place, group, harness);
      const row = stages(place, found);
      if (row && (found.mark === "Off" || found.mark === "Partial"))
        next[found.key] = { ...row, exclude };
    }
    return next;
  };
  /** Changes what "Deploy to" says. The collections that aren't here yet
   * follow, and what is deployed stays as it is. */
  function choose(harness: string) {
    const off = chosen.includes(harness);
    const at = place.key;
    setHarnesses({ ...harnesses, [at]: toggle(chosen, harness) });
    setDraft((prev) => {
      const next = { ...prev };
      for (const { target, action, exclude } of staged) {
        if (action !== "enable" || deployed.has(target.group)) continue;
        if (!off) put(next, target.group, [harness], exclude);
        else if (target.harness === harness)
          delete next[rowKey(machine, target)];
      }
      return next;
    });
  }
  const leftOut = (group: string, only?: string[] | null) =>
    left[place.key + group] ??
    (only
      ? Object.keys(memberships[group]).filter((id) => !only.includes(id))
      : undefined);
  const context: Shelf = {
    place,
    columns,
    items,
    inside,
    tokens,
    initial,
    look: (group, harness) => look(place, group, harness),
    left: (group) => left[place.key + group],
    leave: (group, ids) => {
      const key = place.key + group;
      setLeft({ ...left, [key]: ids });
    },
    ready: chosen.length > 0,
    add: (group, exclude) =>
      setDraft((prev) => put({ ...prev }, group, chosen, exclude)),
    change: (group, ids, include) =>
      setDraft((prev) => {
        const next = { ...prev };
        for (const harness of columns) {
          const { key, active, staged, exclude } = look(place, group, harness);
          if (!active && !staged) continue;
          const { members, excluded } = membership(memberships, group, active);
          const without = new Set(
            staged === "disable" ? members : (exclude ?? excluded),
          );
          for (const id of ids) include ? without.delete(id) : without.add(id);
          const rest = members.filter((id) => without.has(id));
          const same =
            rest.length ===
              members.filter((id) => excluded.includes(id)).length &&
            rest.every((id) => excluded.includes(id));
          if (rest.length === members.length)
            active
              ? (next[key] = removal(station, active.target))
              : delete next[key];
          else if (!active) next[key] = { ...next[key], exclude: rest };
          else if (same) delete next[key];
          else next[key] = { ...refresh(station, active), exclude: rest };
        }
        return next;
      }),
    opened: (id) => opened.includes(id),
    toggle: (id) => setOpened(toggle(opened, id)),
    menu(e, group) {
      e.preventDefault();
      e.stopPropagation();
      const box = e.currentTarget.getBoundingClientRect();
      setMenu(
        e.type === "contextmenu"
          ? { ...anchorOf(e), group }
          : { x: box.right, y: box.bottom + 4, end: true, group },
      );
    },
  };
  // A socket does what the same cell of the grid does.
  function press(e: MouseEvent) {
    const button = (e.target as Element).closest<HTMLElement>(
      "button[data-key]",
    );
    const group =
      button?.closest<HTMLElement>("[data-group]")?.dataset.group ?? "";
    const harness = button?.parentElement?.dataset.harness;
    if (!button || !harness) return;
    const found = look(place, group, harness);
    const row = stages(place, found);
    setDraft((prev) => {
      const next = { ...prev };
      if (next[found.key]) delete next[found.key];
      else if (row) next[found.key] = row;
      return next;
    });
  }
  function menuItems(group: string): MenuItem[] {
    const live = columns.filter((h) => {
      const { active, staged } = look(place, group, h);
      return active ? staged !== "disable" : staged;
    });
    return [
      {
        label: "Open in library",
        onSelect: () => openCollection(group),
      },
      {
        label: `Remove from ${name}`,
        disabled: !live.length,
        onSelect: () =>
          setDraft((prev) => {
            const next = { ...prev };
            for (const h of live) {
              const { key, target, active } = look(place, group, h);
              if (active) next[key] = removal(station, target);
              else delete next[key];
            }
            return next;
          }),
      },
      "separator",
      { heading: "Options and time limit" },
      ...columns.map((harness): MenuItem => ({
        label: harness,
        icon: <HarnessLogo name={harness} />,
        onSelect: () => open(station, { group, project, harness }),
      })),
    ];
  }

  // Rows have sockets once a collection is somewhere, and a button until then.
  const deploysTo = (group: string) =>
    columns.some(
      (h) => !["Off", "Partial"].includes(look(place, group, h).mark),
    );
  const isOpen = (group: string) => opened.includes("library:" + group);
  const wired = (group: string) => anyInside(group, inside, isOpen, deploysTo);
  function section(
    title: string,
    groups: string[],
    rows: ReactNode,
    action?: ReactNode,
    about?: string,
    aside?: ReactNode,
  ) {
    const all = title === "Your library" ? [] : groups;
    return (
      <section aria-label={title} className="mt-6">
        <div className="flex min-h-8 flex-wrap items-center gap-2 border-b border-line pr-10.5 pb-1">
          <h3 className="m-0 text-sm font-semibold tracking-normal text-ink normal-case">
            {title}
          </h3>
          <span className="flex flex-1 items-center gap-1 whitespace-nowrap [&_button]:min-h-6.5 [&_button]:flex-none [&_button]:px-2 [&_button]:text-xs [&_button]:text-muted [&_button]:hover:text-ink">
            {action}
          </span>
          {aside}
          <span
            className="flex flex-none justify-end empty:hidden"
            style={{ width: aside ? undefined : socketsWidth(columns) }}
          >
            {(groups.some(wired) ? columns : []).map((harness) => {
              const open = all.filter((g) =>
                ["Off", "Partial"].includes(look(place, g, harness).mark),
              );
              return open.length > 0 && all.length > 1 ? (
                <button
                  key={harness}
                  className="h-6 min-h-6 w-8.5 justify-center p-0"
                  title={`Deploy all of these to ${harness}`}
                  aria-label={`Deploy all of these to ${harness}`}
                  onClick={() =>
                    setDraft((prev) => {
                      const next = { ...prev };
                      for (const g of open) put(next, g, [harness], leftOut(g));
                      return next;
                    })
                  }
                >
                  <HarnessLogo name={harness} className="size-4" />
                </button>
              ) : (
                <span
                  key={harness}
                  className="grid h-6 w-8.5 place-items-center"
                  title={harness}
                >
                  <HarnessLogo name={harness} className="size-4" />
                </span>
              );
            })}
          </span>
        </div>
        {about && <p className="mt-1.5 mb-1 text-xs text-muted">{about}</p>}
        {rows}
      </section>
    );
  }

  const has = (id: string) => [...coming.values()].some((ids) => ids.has(id));
  /** Adds single resources, each with the collection that it is in. */
  function addBest(rows: Best[]) {
    const by = new Map<string, string[]>();
    for (const { id, group } of rows)
      if (!has(id)) by.set(group, [...(by.get(group) ?? []), id]);
    for (const [group, ids] of by)
      if (coming.has(group)) context.change(group, ids, true);
      else
        context.add(
          group,
          Object.keys(memberships[group]).filter((id) => !ids.includes(id)),
        );
  }
  const single = (one: Best) => {
    const item = items.get(one.id)!;
    const added = has(one.id);
    const weight = Math.max(0, ...columns.map((h) => weigh([one.id], h)));
    return (
      <div
        key={one.id}
        className="flex min-h-11 items-center gap-2 border-b border-hairline py-1.5 pr-10.5 pl-7 last:border-b-0 hover:bg-bg"
      >
        <span className="-mx-0.75 flex-none">
          <MemberIcon item={item} catalog={catalog} />
        </span>
        <span className="min-w-0 flex-1 text-sm" title={item.description}>
          <span className="flex min-w-0 items-baseline gap-2">
            <span className="max-w-full flex-none truncate font-medium text-ink">
              {displayName(item)}
            </span>
            <small className="min-w-0 truncate text-xs font-normal text-muted">
              {item.kind === "Skill" ? "" : kindName(item.kind)}
            </small>
          </span>
          <small
            className="block truncate text-xs font-normal text-muted"
            title={one.reason ? evidence(one.reason) : undefined}
          >
            {because(one) || item.description}
          </small>
        </span>
        <button
          className="h-7 min-h-7 max-w-[30%] min-w-0 px-2 py-0 text-xs font-normal text-muted hover:text-ink"
          title={`Open ${one.group} in your library`}
          onClick={() => openCollection(one.group)}
        >
          <span className="truncate">{leafOf(one.group)}</span>
        </button>
        <span className="w-18 flex-none text-right text-xs font-medium whitespace-nowrap text-ink tabular-nums">
          {weight > 0 && `${tokenCount(weight)} tokens`}
        </span>
        <span
          className="flex flex-none justify-end"
          style={{ width: socketsWidth(columns) }}
        >
          <button
            className={cn(
              outline,
              "h-7.5 min-h-7.5 min-w-18 justify-center px-3 text-xs aria-pressed:border-purple aria-pressed:bg-pale",
            )}
            aria-pressed={added}
            aria-label={`${added ? "Remove" : "Add"} ${item.name}`}
            disabled={!chosen.length && !added}
            onClick={() => {
              if (!added) return addBest([one]);
              for (const [group, ids] of coming)
                if (ids.has(one.id)) context.change(group, [one.id], false);
            }}
          >
            {added ? "Added" : "Add"}
          </button>
        </span>
      </div>
    );
  };
  // An older RigRune on another machine has no levels, and can't ask.
  const choices = found?.level && (
    <div className="ml-auto flex items-center gap-2">
      {project && found.installed && (
        <button
          className={cn(outline, "min-h-7.5 gap-1.5 px-2.5 text-xs")}
          title="Have a model look through your library for this project"
          disabled={!!asked?.batch}
          onClick={() => setAsking(true)}
        >
          <Sparkles className="size-3.5 text-purple" />
          Ask harness
        </button>
      )}
      <div className={seg} role="group" aria-label="How much to suggest">
        {levels.map(({ value, label, about }) => (
          <button
            key={value}
            className={segButton}
            title={project ? about : undefined}
            aria-pressed={level === value}
            onClick={() => {
              setLevel(value);
              setMore(false);
            }}
          >
            {label}
          </button>
        ))}
      </div>
    </div>
  );
  const shown = best.slice(0, more ? undefined : ten);
  /** Adds the rest of a section, also what "Show more" hides. */
  const addRest = (rest: number, all: number, add: () => void) =>
    rest > 1 && (
      <button disabled={!chosen.length} onClick={add}>
        {rest < all ? "Add the other" : "Add all"} {rest}
      </button>
    );
  const addAll = (rows: Best[]) => {
    const rest = rows.filter(({ id }) => !has(id));
    return addRest(rest.length, rows.length, () => addBest(rest));
  };
  const suggestion = ({ group, reasons, only, picks = [] }: Suggestion) => {
    const names = picks.map(({ id }) => items.get(id));
    const share = picks[0] && popularity(picks[0]);
    return (
      <CollectionRow
        key={group}
        group={group}
        section="suggested"
        only={only ?? undefined}
        fits={fitting(group)}
        picks={picks}
        why={
          <span title={reasons.map(evidence).join("\n") || undefined}>
            {!share
              ? reasons.slice(0, 3).map(evidence).join(", ")
              : (picks.length > 1 ? "In up to " : "In ") +
                share +
                ": " +
                some(names.map((item) => item && displayName(item)))}
          </span>
        }
      />
    );
  };
  /** What fits of each collection and isn't added yet. */
  const adding = fits.flatMap(({ group }) => {
    const ids = fitting(group)!.filter((id) => !coming.get(group)?.has(id));
    return ids.length ? [{ group, ids }] : [];
  });
  return (
    <>
      {gone ? (
        <p className="mt-0 mb-3 text-sm text-muted">
          This folder is no longer there. Put it back, or remove what was
          deployed to it.
        </p>
      ) : (
        // It stays in view, because what someone adds below changes it.
        <div className="header-row sticky top-(--head) z-5 -mx-6.5 -mt-1 bg-surface px-6.5 py-2 max-[1150px]:-mx-4 max-[1150px]:px-4">
          <div className="flex max-w-[1180px] flex-wrap items-center justify-between gap-x-6 gap-y-2">
            <div
              role="group"
              aria-label="Deploy to"
              className="flex flex-wrap items-center gap-1.25"
            >
              <span className="mr-1.5 text-sm font-medium">Deploy to</span>
              {names.map((harness) => {
                const on = chosen.includes(harness);
                return (
                  <button
                    key={harness}
                    className={cn(
                      outline,
                      "min-h-7.5 gap-1.5 px-2 text-xs aria-pressed:border-purple aria-pressed:bg-pale",
                    )}
                    aria-pressed={on}
                    aria-label={harness}
                    title={on ? undefined : `Also deploy to ${harness}`}
                    onClick={() => choose(harness)}
                  >
                    <HarnessLogo name={harness} className="size-4" />
                    {on && harness}
                  </button>
                );
              })}
            </div>
            {!chosen.length ? (
              <span className="text-sm text-muted">
                Choose at least one harness.
              </span>
            ) : (
              totals.length > 0 && <Weight totals={totals} />
            )}
          </div>
        </div>
      )}
      <div className="@container max-w-[1180px] min-w-0" onClick={press}>
        {!gone && totals.some(({ crowded }) => crowded) && (
          <p className="mt-1 mb-0 text-sm text-warn">
            Claude Code has room for about {tokenCount(room)} tokens of skills.
            It leaves out descriptions beyond that, so it may overlook a skill.
          </p>
        )}
        <ShelfContext value={context}>
          {words && !gone ? (
            <>
              {hits.length > 0 &&
                section(
                  "In your library",
                  rows,
                  results.map(({ group, ids, described }) => (
                    <CollectionRow
                      key={group}
                      group={group}
                      section="search"
                      browse={!ids}
                      hits={ids}
                      why={
                        ids &&
                        (described ? "Mentioned in " : "Has ") +
                          some(ids.map((id) => items.get(id)?.name))
                      }
                    />
                  )),
                )}
              {results.length < hits.length && (
                <button
                  className={option}
                  onClick={() => setLimit(limit + first)}
                >
                  Show more of {hits.length}
                </button>
              )}
              {!hits.length && (
                <div className="mt-6 flex flex-wrap items-center gap-2.5 text-sm text-muted">
                  Nothing in your library is about “{words}”.
                  <button
                    className={cn(outline, "min-h-7.5 px-2.5 text-xs")}
                    onClick={() => find(words)}
                  >
                    Search Discover
                  </button>
                </div>
              )}
            </>
          ) : (
            <>
              {initial &&
                !gone &&
                memberships[initial] &&
                !mine.includes(initial) &&
                !suits.has(initial) &&
                section(
                  "Chosen in your library",
                  [initial],
                  <CollectionRow group={initial} section="initial" />,
                )}
              {mine.length > 0 &&
                section(
                  project ? "In this project" : "In Home",
                  mine,
                  mine.map((g) => (
                    <CollectionRow
                      key={g}
                      group={g}
                      section="mine"
                      fits={fitting(g)}
                    />
                  )),
                  here.length > 1 && (
                    <button
                      onClick={() =>
                        setDraft((prev) => ({
                          ...prev,
                          ...Object.fromEntries(
                            here.map((a) => [
                              look(place, a.target.group, a.target.harness).key,
                              removal(station, a.target),
                            ]),
                          ),
                        }))
                      }
                    >
                      Remove all
                    </button>
                  ),
                )}
              {!here.length && !staged.length && (
                <p
                  className={cn(change, placeholder, "mt-3 mb-0 py-0 text-sm")}
                >
                  Nothing is deployed here.
                  {!project && " What you add loads in every project."}
                </p>
              )}
              {fromHome.size > 0 && (
                <p className="mt-3 mb-0 text-sm text-muted">
                  {list.format([
                    ...[...fromHome].slice(0, 4),
                    ...(fromHome.size > 4 ? [`${fromHome.size - 4} more`] : []),
                  ])}{" "}
                  also {fromHome.size === 1 ? "loads" : "load"} here from{" "}
                  <button
                    className="inline min-h-0 rounded-sm p-0 font-medium text-purple hover:bg-transparent hover:underline"
                    onClick={() => show(home.key)}
                  >
                    Home
                  </button>
                  .
                </p>
              )}
              {asked && !gone && (
                <Asked asked={asked} nothing={!extra.length} stop={stop} />
              )}
              {extra.length > 0 &&
                section(
                  `Suggested by ${asked!.answer!.harness}`,
                  [],
                  extra.map(single),
                  addAll(extra),
                  wish && `“${wish}”`,
                )}
              {shown.length > 0 &&
                section(
                  title,
                  [],
                  <>
                    {shown.map(single)}
                    {!more && best.length > ten && (
                      <button className={option} onClick={() => setMore(true)}>
                        Show {best.length - ten} more
                      </button>
                    )}
                  </>,
                  addAll(best),
                  undefined,
                  choices,
                )}
              {found?.level &&
                !fits.length &&
                !best.length &&
                section(
                  title,
                  [],
                  <p className="mt-2 mb-0 text-sm text-muted">
                    {suggested.length
                      ? `Everything suggested for ${project ? "this project" : "Home"} is here already.`
                      : project && !found.technologies?.length
                        ? "RigRune found no package files or code here that it knows."
                        : "Nothing in your library fits."}
                  </p>,
                  undefined,
                  undefined,
                  choices,
                )}
              {fits.length > 0 &&
                section(
                  best.length ? "Collections that fit" : title,
                  fits.map((fit) => fit.group),
                  fits.map(suggestion),
                  addRest(adding.length, fits.length, () => {
                    for (const { group, ids } of adding)
                      if (coming.has(group)) context.change(group, ids, true);
                      else context.add(group, leftOut(group, ids) ?? []);
                  }),
                  undefined,
                  !best.length && choices,
                )}
              {!gone && (
                <Absent
                  key={place.key}
                  choices={found?.absent ?? []}
                  catalog={catalog}
                  view={(entry) => find(entry.name, entry)}
                />
              )}
              {reading && !found && project && (
                <p
                  role="status"
                  className="mt-6 mb-0 flex items-center gap-2 text-sm text-muted"
                >
                  <RefreshCw className="size-3.5 animate-spin" />
                  Looking for what suits this project…
                </p>
              )}
              {error && !found && !gone && (
                <p className="mt-6 mb-0 text-sm text-muted">
                  No suggestions. {error.replace(/^Error: /, "")}
                </p>
              )}
              {!gone && (found?.missing ?? []).length > 0 && (
                <div className="mt-3 flex flex-wrap items-center gap-1.5 text-sm text-muted">
                  <span className="mr-1">Nothing in your library for</span>
                  {found!.missing.map((reason) => (
                    <button
                      key={reason.name}
                      className={cn(outline, "min-h-7 gap-1.5 px-2.25 text-xs")}
                      title={evidence(reason)}
                      aria-label={`Find ${reason.name} in Discover`}
                      onClick={() => find(reason.name)}
                    >
                      <Search className="size-3.5" />
                      {reason.name}
                    </button>
                  ))}
                </div>
              )}
              {!gone &&
                top.length > 0 &&
                section(
                  "Your library",
                  top,
                  top.map((g) => (
                    <CollectionRow key={g} group={g} section="library" browse />
                  )),
                )}
            </>
          )}
        </ShelfContext>
        {asking && (
          <AskDialog
            place={place}
            names={names}
            first={chosen}
            ask={(question) => void ask(question, level)}
            close={() => setAsking(false)}
          />
        )}
        {menu && (
          <ContextMenu
            label={"Actions for " + menu.group}
            at={menu}
            items={menuItems(menu.group)}
            onClose={() => setMenu(undefined)}
          />
        )}
      </div>
    </>
  );
}

/** How a question to a harness goes, unless it found something. */
function Asked({
  asked: { harness, batch, read, problem, answer },
  nothing,
  stop,
}: {
  asked: NonNullable<ReturnType<typeof useAsk>["asked"]>;
  /** It chose nothing that shows. */
  nothing: boolean;
  stop: () => void;
}) {
  if (batch)
    return (
      <p
        role="status"
        className="mt-6 mb-0 flex min-h-7 items-center gap-2 text-sm text-muted"
      >
        <RefreshCw className="size-3.5 animate-spin" />
        {harness} is looking through{" "}
        {read ? "the project and your library" : "your library"}…
        <button
          className={cn(outline, "min-h-7 px-2.25 text-xs")}
          onClick={stop}
        >
          Stop
        </button>
      </p>
    );
  if (problem)
    return (
      <p role="alert" className={cn(alert, "mt-6 mb-0 whitespace-pre-wrap")}>
        {harness} gave no answer. {problem}
      </p>
    );
  if (!answer || !nothing) return null;
  return (
    <p role="status" className="mt-6 mb-0 text-sm text-muted">
      {answer.prompt
        ? `${answer.harness} found nothing for “${answer.prompt}”.`
        : `${answer.harness} found nothing else that fits.`}
    </p>
  );
}

/** What many projects have and the library doesn't. */
function Absent({
  choices,
  catalog,
  view,
}: {
  choices: Choice[];
  catalog: Catalog;
  view: (entry: Entry) => void;
}) {
  const [all, setAll] = useState(false);
  const rows = varied(choices);
  if (!rows.length) return null;
  return (
    <section aria-label="Not in your library" className="mt-6">
      <h3 className="m-0 flex min-h-8 items-center border-b border-line pb-1 text-sm font-semibold tracking-normal text-ink normal-case">
        Not in your library
      </h3>
      {rows.slice(0, all ? undefined : few).map((choice) => {
        const entry = entryOf(choice);
        const kind = entry.repo ? "Skill" : "MCP";
        return (
          <div
            key={(entry.repo ?? "") + entry.name}
            className="flex items-center gap-2 min-h-11 border-b border-hairline py-1.5 pr-10.5 pl-7 last:border-b-0 hover:bg-bg"
          >
            <ResourceIcon
              kind={kind}
              icon={resolveIcon(
                { ...entry, kind, publisher: publisher(entry) },
                catalog,
              )}
              className="-mx-0.75 size-6 flex-none"
            />
            <span className="min-w-0 flex-1 text-sm">
              <span className="flex min-w-0 items-baseline gap-2">
                <span className="max-w-full flex-none truncate font-medium text-ink">
                  {entry.name}
                </span>
                <small className="min-w-0 truncate text-xs font-normal text-muted">
                  {publisher(entry)}
                </small>
              </span>
              <small
                className="block truncate text-xs font-normal text-muted"
                title={entry.description}
              >
                {entry.reason}
              </small>
            </span>
            <button
              className={cn(outline, "h-7.5 min-h-7.5 px-3 text-xs")}
              aria-label={"View " + entry.name}
              title="Open it in Discover"
              onClick={() => view(entry)}
            >
              View
            </button>
          </div>
        );
      })}
      {!all && rows.length > few && (
        <button className={option} onClick={() => setAll(true)}>
          Show {rows.length - few} more
        </button>
      )}
    </section>
  );
}

/** Why a resource suits a project, in one line. */
function because({ reason, share, with: technology, also }: Best) {
  const common = share && Math.round(share) > 0;
  return [
    common
      ? `In ${popularity({ share, with: technology ?? null })}`
      : reason && evidence(reason),
    also && `Also in ${also.split("/").at(-1)}`,
  ]
    .filter(Boolean)
    .join(". ");
}

/** What a place adds to every session of each harness, and what the staged
 * changes do to it. */
function Weight({
  totals,
}: {
  totals: { harness: string; sum: number; more: number; crowded: boolean }[];
}) {
  return (
    <div
      role="group"
      aria-label="Tokens per session"
      className="flex flex-wrap items-baseline gap-x-4 gap-y-1 tabular-nums"
    >
      {totals.map(({ harness, sum, more, crowded }) => (
        <span
          key={harness}
          className="flex items-baseline gap-1.5"
          title={`${harness}: about ${sum.toLocaleString("en")} tokens at the start of every session`}
        >
          <HarnessLogo name={harness} className="size-4 self-center" />
          <b
            className={cn(
              "text-lg leading-none font-semibold text-ink",
              crowded && "text-warn",
            )}
          >
            {tokenCount(sum)}
          </b>
          {more !== 0 && (
            <small className="text-xs font-medium text-purple">
              {more > 0 ? "+" : "−"}
              {tokenCount(Math.abs(more))}
            </small>
          )}
        </span>
      ))}
      <span className="text-xs text-muted">tokens per session</span>
    </div>
  );
}

/** The first few names, and how many more there are. */
function some(names: (string | undefined)[]) {
  // A skill and a server can have the same name.
  const known = [...new Set(names.filter((name) => name !== undefined))];
  const more = known.length - 3;
  return list.format([
    ...known.slice(0, more === 1 ? 4 : 3),
    ...(more > 1 ? [`${more} more`] : []),
  ]);
}

/** Whether something holds for a folder, or for what shows inside it. */
function anyInside(
  group: string,
  inside: Map<string, string[]>,
  open: (group: string) => boolean,
  holds: (group: string) => boolean,
): boolean {
  return (
    holds(group) ||
    (open(group) &&
      (inside.get(group) ?? []).some((g) => anyInside(g, inside, open, holds)))
  );
}
