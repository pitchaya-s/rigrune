import { ChevronRight, Ellipsis } from "lucide-react";
import {
  createContext,
  useContext,
  useEffect,
  useRef,
  useState,
  type MouseEvent,
  type ReactNode,
} from "react";
import { CollectionFolder } from "../components/CollectionFolder";
import { MemberIcon } from "../components/resources/ResourceIcon";
import { ShowMore } from "../components/ShowMore";
import { cn, outline } from "../components/ui";
import { popularity } from "../discover/choices";
import { folderOf, leafOf } from "../lib/collections";
import { displayName, kindName } from "../lib/kinds";
import type { Resource } from "../lib/types";
import { useNow } from "../lib/now";
import { when } from "../lib/when";
import { tokenCount } from "../library/activity";
import { Cell } from "./Cell";
import type { Place } from "./DeploymentLocations";
import type { Look } from "./looks";
import type { Pick } from "./suggestions";
import { membership } from "./updates";

export const count = (n: number, noun = "resource") =>
  `${n.toLocaleString("en")} ${noun}${n === 1 ? "" : "s"}`;

/** The place that the rows are about, and what they can do to it. */
export type Shelf = {
  place: Place;
  /** The harnesses with a socket in each row. */
  columns: string[];
  look: (group: string, harness: string) => Look;
  items: Map<string, Resource>;
  /** The collections in each folder, in the order of the library. */
  inside: Map<string, string[]>;
  tokens: Record<string, Record<string, number>>;
  /** What to leave out of a collection when it is added. */
  left: (group: string) => string[] | undefined;
  leave: (group: string, ids: string[]) => void;
  /** Whether there is a harness to add collections to. */
  ready: boolean;
  add: (group: string, exclude: string[]) => void;
  /** Adds or removes resources in every harness that has the collection. */
  change: (group: string, ids: string[], include: boolean) => void;
  opened: (id: string) => boolean;
  toggle: (id: string) => void;
  menu: (e: MouseEvent<HTMLElement>, group: string) => void;
  /** The collection someone came here with. */
  initial: string;
};
export const ShelfContext = createContext<Shelf>(null!);

/** The width of the sockets, or of the button in their place. */
export const socketsWidth = (columns: string[]) =>
  Math.max(columns.length * 34, 72);

type Props = {
  group: string;
  /** Where the row is. One collection can be in several sections. */
  section: string;
  /** Why it is here. */
  why?: ReactNode;
  /** The resources to add, when that isn't everything. */
  only?: string[];
  /** What suits the project. Some of it can be there already. */
  fits?: string[];
  /** The resources that a search found. */
  hits?: string[];
  /** The ones that many projects have. */
  picks?: Pick[];
  /** Shows what is in a folder as rows of their own. */
  browse?: boolean;
  depth?: number;
};

export function CollectionRow({
  group,
  section,
  why,
  only,
  fits = [],
  hits,
  picks,
  browse,
  depth = 0,
}: Props) {
  const shelf = useContext(ShelfContext);
  const now = useNow();
  const { place, columns, items, tokens, initial } = shelf;
  const { catalog, memberships } = place.station.data;
  const members = Object.keys(memberships[group] ?? {});
  const looks = columns.map((h) => shelf.look(group, h));
  const live = looks.filter((l) => l.active || l.staged);
  const kept = new Set<string>();
  for (const { active, staged, exclude } of live)
    if (staged !== "disable") {
      const without = new Set(
        exclude ?? membership(memberships, group, active).excluded,
      );
      for (const id of members) if (!without.has(id)) kept.add(id);
    }
  if (!live.length) {
    const without = new Set(
      shelf.left(group) ?? (only && members.filter((id) => !only.includes(id))),
    );
    for (const id of members) if (!without.has(id)) kept.add(id);
  }
  const addable =
    !live.length && looks.every((l) => ["Off", "Partial"].includes(l.mark));
  const id = section + ":" + group;
  const open = shelf.opened(id);
  const row = useRef<HTMLDivElement>(null);
  const chosen = section === "initial" && group === initial;
  useEffect(() => {
    if (chosen) row.current?.scrollIntoView({ block: "nearest" });
  }, [chosen]);

  const pending = looks.find((l) => l.pending && !l.staged);
  const expires = looks.find((l) => l.active?.expires)?.active?.expires;
  const covered =
    !live.length &&
    looks.length > 0 &&
    looks.every((l) => l.mark === "Provided");
  const note = pending ? (
    <span className="text-warn">Update available: {pending.pending}</span>
  ) : expires ? (
    "Expires " + when(expires, now)
  ) : covered ? (
    `Already comes with ${looks[0].via}`
  ) : (
    why
  );
  const weight = Math.max(
    0,
    ...columns.map((h) => {
      let sum = 0;
      for (const id of kept) sum += tokens[id]?.[h] ?? 0;
      return sum;
    }),
  );
  const some = kept.size < members.length && kept.size > 0;
  // Someone who has most of it left out the rest.
  const more =
    live.length && kept.size * 2 <= fits.length
      ? fits.filter((id) => !kept.has(id))
      : [];
  const children = shelf.inside.get(group) ?? [];
  const folder = browse && !live.length && children.length > 0;
  const pad = 8 + depth * 18;
  return (
    <div
      ref={row}
      data-group={group}
      className="border-b border-hairline last:border-b-0"
    >
      <div
        className="group/row flex items-center gap-2 pr-1.5 hover:bg-bg"
        style={{ paddingLeft: pad }}
        onContextMenu={(e) => shelf.menu(e, group)}
      >
        <button
          className="min-h-11 min-w-0 flex-1 justify-start gap-2 rounded-none px-0 py-1.5 text-left hover:bg-transparent focus-visible:-outline-offset-2"
          aria-expanded={open}
          aria-label={group}
          title={group}
          onClick={() => shelf.toggle(id)}
        >
          <ChevronRight
            className={cn(
              "size-3! flex-none text-muted [transition:rotate_0.15s]",
              open && "rotate-90",
            )}
          />
          <CollectionFolder
            name={group}
            catalog={catalog}
            className="size-4.5 flex-none"
          />
          <span className="min-w-0 flex-1">
            <span className="flex min-w-0 items-baseline gap-2">
              <span className="truncate font-medium text-ink">
                {leafOf(group)}
              </span>
              {!depth && folderOf(group) && (
                <small className="min-w-0 shrink-99 truncate text-xs font-normal text-muted">
                  {folderOf(group)}
                </small>
              )}
            </span>
            {note && (
              <small className="block truncate text-xs font-normal text-muted">
                {note}
              </small>
            )}
          </span>
        </button>
        <span className="flex-none text-right text-xs whitespace-nowrap text-muted tabular-nums">
          {folder
            ? count(children.length, "collection")
            : some
              ? `${kept.size} of ${count(members.length)}`
              : count(members.length)}
          {weight > 0 && (
            <small
              className="block text-2xs"
              title={columns
                .map((h) => {
                  let sum = 0;
                  for (const id of kept) sum += tokens[id]?.[h] ?? 0;
                  return `${h}: about ${tokenCount(sum)} tokens`;
                })
                .join("\n")}
            >
              {tokenCount(weight)} tokens
            </small>
          )}
        </span>
        {more.length > 0 && (
          <button
            className="h-7 min-h-7 flex-none px-2 py-0 text-xs text-muted hover:text-ink"
            title={more.map((id) => items.get(id)?.name).join("\n")}
            onClick={() => shelf.change(group, more, true)}
          >
            Add {more.length} more that {more.length === 1 ? "fits" : "fit"}
          </button>
        )}
        {section === "search" && (
          <span className="flex w-29 flex-none justify-end">
            {hits && addable && hits.length < members.length && (
              <button
                className="h-7 min-h-7 px-2 py-0 text-xs text-muted hover:text-ink"
                title={hits.map((id) => items.get(id)?.name).join("\n")}
                onClick={() =>
                  shelf.add(
                    group,
                    members.filter((id) => !hits.includes(id)),
                  )
                }
              >
                Add only{" "}
                {hits.length === 1 ? "that one" : `those ${hits.length}`}
              </button>
            )}
          </span>
        )}
        <span
          className="flex flex-none items-center justify-end"
          style={{ width: socketsWidth(columns) }}
        >
          {addable ? (
            <button
              className={cn(
                outline,
                "h-7.5 min-h-7.5 px-3 text-xs",
                // Few people want all of a folder.
                folder &&
                  "opacity-0 group-hover/row:opacity-100 focus-visible:opacity-100",
              )}
              aria-label={"Add " + group}
              disabled={!shelf.ready || !kept.size}
              title={
                !shelf.ready
                  ? "Choose a harness first"
                  : folder
                    ? `Add all ${count(members.length)} in it`
                    : undefined
              }
              onClick={() =>
                shelf.add(
                  group,
                  members.filter((id) => !kept.has(id)),
                )
              }
            >
              {some ? `Add ${kept.size}` : "Add"}
            </button>
          ) : (
            looks.map((look) => (
              <span
                key={look.key}
                className="w-8.5 flex-none"
                data-harness={look.target.harness}
              >
                <Cell place={place} look={look} compact />
              </span>
            ))
          )}
        </span>
        <button
          className="size-7 min-h-7 flex-none justify-center p-0 text-muted hover:text-ink [&_svg]:size-4"
          aria-label={"More for " + group}
          aria-haspopup="menu"
          onClick={(e) => shelf.menu(e, group)}
        >
          <Ellipsis />
        </button>
      </div>
      {open &&
        (folder ? (
          <div className="border-t border-hairline">
            {children.map((child) => (
              <CollectionRow
                key={child}
                group={child}
                section={section}
                browse
                depth={depth + 1}
              />
            ))}
          </div>
        ) : (
          <Contents
            group={group}
            kept={kept}
            hits={hits}
            picks={picks}
            pad={pad + 20}
            fixed={covered}
            tick={(ids, include) =>
              live.length
                ? shelf.change(group, ids, include)
                : shelf.leave(
                    group,
                    members.filter((id) =>
                      ids.includes(id) ? !include : !kept.has(id),
                    ),
                  )
            }
          />
        ))}
    </div>
  );
}

/** How many resources an open collection shows at first. */
const first = 40;

function Contents({
  group,
  kept,
  hits = [],
  picks = [],
  pad,
  fixed,
  tick,
}: {
  group: string;
  kept: Set<string>;
  hits?: string[];
  picks?: Pick[];
  pad: number;
  /** Another deployment decides what is in it. */
  fixed: boolean;
  tick: (ids: string[], include: boolean) => void;
}) {
  const { place, items } = useContext(ShelfContext);
  const { catalog, memberships } = place.station.data;
  const [limit, setLimit] = useState(first);
  const from = (why: string[]) =>
    why.some((w) => !w.startsWith("Included"))
      ? ""
      : (why[0]?.split(" · ").at(-1) ?? "");
  const rows = Object.entries(memberships[group] ?? {})
    .map(([id, why]) => {
      const pick = picks.find((p) => p.id === id);
      return {
        id,
        item: items.get(id),
        // The ones that many projects have come first, wherever they are from.
        from: pick ? "" : from(why),
        pick,
        hit: hits.includes(id),
      };
    })
    .sort(
      (a, b) =>
        Number(b.hit) - Number(a.hit) ||
        (b.pick?.share ?? 0) - (a.pick?.share ?? 0) ||
        a.from.localeCompare(b.from) ||
        (a.item?.name ?? a.id).localeCompare(b.item?.name ?? b.id),
    );
  const ids = rows.map((r) => r.id);
  if (!rows.length)
    return (
      <p
        className="m-0 border-t border-hairline py-2.5 text-sm text-muted"
        style={{ paddingLeft: pad }}
      >
        This collection is empty.
      </p>
    );
  const line =
    "m-0! flex! min-w-0 items-center gap-2.25 py-0.75 pr-3 font-normal!";
  return (
    <div
      className="border-t border-hairline bg-[color-mix(in_srgb,var(--bg)_45%,transparent)] py-1.5"
      style={{ paddingLeft: pad }}
    >
      {!fixed && rows.length > 1 && (
        <label className={cn(line, "cursor-pointer text-xs text-muted")}>
          <input
            type="checkbox"
            checked={kept.size === ids.length}
            ref={(el) => {
              if (el)
                el.indeterminate = kept.size > 0 && kept.size < ids.length;
            }}
            onChange={() => tick(ids, kept.size < ids.length)}
          />
          {kept.size === ids.length
            ? `All ${count(ids.length)}`
            : `${kept.size} of ${ids.length} chosen`}
        </label>
      )}
      {rows.slice(0, limit).map(({ id, item, from, pick }, i) => (
        <div key={id}>
          {from && from !== rows[i - 1]?.from && (
            <h4 className="mt-2 mb-0.5 text-xs font-medium text-muted">
              {leafOf(from)}
            </h4>
          )}
          <label
            className={cn(line, !fixed && "cursor-pointer")}
            title={item?.description || id}
          >
            {!fixed && (
              <input
                type="checkbox"
                checked={kept.has(id)}
                onChange={() => tick([id], !kept.has(id))}
              />
            )}
            <MemberIcon item={item} catalog={catalog} />
            <span className="max-w-[45%] flex-none truncate text-sm text-ink">
              {item ? displayName(item) : id}
            </span>
            <small className="min-w-0 flex-1 truncate text-xs text-muted">
              {item?.kind === "Skill" ? item.description : ""}
            </small>
            {item && item.kind !== "Skill" && (
              <small className="flex-none text-xs text-muted">
                {kindName(item.kind)}
              </small>
            )}
            {pick && (
              <small className="flex-none text-xs text-muted tabular-nums">
                {popularity(pick)}
              </small>
            )}
          </label>
        </div>
      ))}
      <ShowMore total={rows.length} shown={limit} show={setLimit} />
    </div>
  );
}
