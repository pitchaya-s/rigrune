import { ArrowLeft, NotebookPen, SlidersHorizontal } from "lucide-react";
import { Fragment, useEffect, useMemo, useState, type ReactNode } from "react";
import {
  CollectionFolder,
  CollectionGlyph,
} from "../components/CollectionFolder";
import { FileDifferences } from "../components/FileDifferences";
import { Prose } from "../components/Prose";
import { ShowMore, step } from "../components/ShowMore";
import { ResourceIcon } from "../components/resources/ResourceIcon";
import { resolveIcon } from "../components/resources/icons";
import { change, cn, goBack, primary, seg, segButton } from "../components/ui";
import { short } from "../app/navigation";
import { displayName, kindName } from "../lib/kinds";
import type { Catalog, Difference, Resource } from "../lib/types";
import { changesIn, going, sameHold, toggled } from "./hold";
import {
  counted,
  named,
  type Hold,
  type Picks,
  type Pick,
  type Repository,
  type Skipped,
  type SyncConflict,
  type SyncPlan,
  type SyncRow,
} from "./git";
import { card, lead } from "../deploy/styles";
import { Footer } from "../deploy/TransferReview";

type Shown = { catalog: Catalog; home: string };

function Icon({
  kind,
  name,
  catalog,
}: {
  kind: string;
  name: string;
  catalog: Catalog;
}) {
  if (kind === "Collection")
    return (
      <span className="grid size-7 flex-none place-items-center">
        <CollectionFolder name={name} catalog={catalog} />
      </span>
    );
  if (kind === "Note" || kind === "Config")
    return (
      <span className="grid size-7 flex-none place-items-center text-muted">
        {kind === "Note" ? (
          <NotebookPen className="size-4" />
        ) : (
          <SlidersHorizontal className="size-4" />
        )}
      </span>
    );
  const item = { kind: kind as Resource["kind"], name };
  return (
    <ResourceIcon
      kind={item.kind}
      icon={resolveIcon(item, catalog)}
      className="size-7 rounded-md"
    />
  );
}

const changed = { add: "New", update: "Changed", remove: "Removed" };

/** The files of a row that the review only counts. */
type Look = (list: string, key: string) => Promise<Difference[]>;

function LaterFiles({
  look,
  list,
  row,
  className,
}: {
  look: Look;
  list: string;
  row: { key: string; omitted?: number };
  className?: string;
}) {
  const [files, setFiles] = useState<Difference[]>();
  const [problem, setProblem] = useState("");
  useEffect(() => {
    let active = true;
    look(list, row.key)
      .then((found) => active && setFiles(found))
      .catch((e) => active && setProblem(String(e)));
    return () => {
      active = false;
    };
  }, [list, row.key]);
  if (files) return <FileDifferences files={files} className={className} />;
  return (
    <p
      role={problem ? "alert" : "status"}
      className="m-0 border-t border-line px-3 py-2.5 text-sm text-muted"
    >
      {!problem ? (
        "Getting " + counted(row.omitted!, "file") + "…"
      ) : problem.includes("unknown variant") ? (
        counted(row.omitted!, "file") +
        ". Update RigRune on that machine to see what is in them."
      ) : (
        <Prose>{problem.replace(/^(Error: )+/, "")}</Prose>
      )}
    </p>
  );
}

/** Which changes wait, for one way they go. */
type Waits = {
  held: Set<string>;
  within: Map<string, Set<string>>;
  toggle: (rows: SyncRow[], hold: boolean) => void;
};

/** Ticked while the change is part of the sync. */
function Ticked({
  rows,
  label,
  waits: { held, within, toggle },
  className,
}: {
  rows: SyncRow[];
  label: string;
  waits: Waits;
  className?: string;
}) {
  const keys = rows.flatMap((row) => [
    row.key,
    ...((row.kind === "Collection" && within.get(row.name)) || []),
  ]);
  const waiting = keys.filter((key) => held.has(key)).length;
  const some = waiting > 0 && waiting < keys.length;
  return (
    <input
      type="checkbox"
      className={cn("m-0", className)}
      aria-label={label}
      checked={!waiting}
      ref={(input) => {
        if (input) input.indeterminate = some;
      }}
      onChange={() => toggle(rows, !waiting)}
    />
  );
}

type Member = { row: SyncRow; how: "New" | "Added" | "Taken out" | "Removed" };

/** What goes in and out of each collection. */
function membersOf(rows: SyncRow[]) {
  const all = new Map<string, Member[]>();
  const put = (names: string[] | undefined, row: SyncRow, how: Member["how"]) =>
    names?.forEach((name) => {
      if (!all.has(name)) all.set(name, []);
      all.get(name)!.push({ row, how });
    });
  for (const row of rows) {
    if (row.change === "add") put(row.collections, row, "New");
    else if (row.change === "remove") put(row.collections, row, "Removed");
    else {
      put(row.joins, row, "Added");
      put(row.leaves, row, "Taken out");
    }
  }
  return all;
}

const gone = (how: string) => how === "Taken out" || how === "Removed";

function Members({
  members,
  catalog,
  waits,
}: {
  members: Member[];
  catalog: Catalog;
  waits?: Waits;
}) {
  const [shown, show] = useState(20);
  return (
    <ul className="-mt-1.5 mb-0 -ml-1.25 list-none p-0">
      {members.slice(0, shown).map(({ row, how }) => (
        <li
          key={row.key}
          className={cn(
            "flex items-center gap-2 py-0.75",
            waits?.held.has(row.key) && "[&>:not(input)]:opacity-55",
          )}
        >
          {waits && (
            <Ticked
              rows={[row]}
              label={"Sync " + displayName(row)}
              waits={waits}
              className="ml-1.25"
            />
          )}
          <Icon {...row} catalog={catalog} />
          <span className="min-w-0 truncate">{displayName(row)}</span>
          <small className="flex-none">{kindName(row.kind)}</small>
          <small
            className={cn(
              "ml-auto flex-none font-medium",
              gone(how) ? "text-danger" : "text-green",
            )}
          >
            {how}
          </small>
        </li>
      ))}
      {members.length > shown && (
        <li>
          <button
            className="mt-1 px-0 text-purple hover:bg-transparent hover:underline"
            onClick={() => show(members.length)}
          >
            Show {members.length - shown} more
          </button>
        </li>
      )}
    </ul>
  );
}

/** Everything about a change that isn't in its files. */
function About({
  row,
  incoming,
  members,
  shown: { catalog, home },
  waits,
}: {
  row: SyncRow;
  incoming: boolean;
  members: Member[];
  shown: Shown;
  waits?: Waits;
}) {
  const facts: [string, ReactNode][] = [];
  const names = (list: string[]) => list.join(", ");
  if (row.kind === "Collection") {
    const [old, now] = row.looks ?? [];
    const glyph = (look: NonNullable<typeof old>) => (
      <CollectionGlyph
        name={row.name}
        icon={look.icon ?? undefined}
        color={look.color ?? undefined}
        className="size-4.5"
      />
    );
    if (old && now && (old.icon !== now.icon || old.color !== now.color))
      facts.push([
        "Icon",
        <span className="flex items-center gap-2">
          {glyph(old)} becomes {glyph(now)}
        </span>,
      ]);
    const used = row.detail.filter((text) => /deployed/i.test(text));
    if (used.length)
      facts.push([
        "Harnesses",
        <>
          {used.join(". ")}.{" "}
          <span className="text-muted">
            {incoming
              ? "RigRune can suggest the same here. Nothing is deployed until you review it."
              : "Your other computers can suggest the same. Turn this off under Change what syncs."}
          </span>
        </>,
      ]);
    if (members.length)
      facts.push([
        "Resources",
        <Members members={members} catalog={catalog} waits={waits} />,
      ]);
    const other = row.detail.filter(
      (text) => !used.includes(text) && text !== "Another color or icon",
    );
    if (other.length || !facts.length)
      facts.unshift([
        "Change",
        names(other) ||
          (row.change === "add"
            ? "A collection or folder without resources of its own"
            : row.change === "remove"
              ? "Only the collection goes away"
              : names(row.detail)),
      ]);
  } else {
    const { collections = [], joins = [], leaves = [] } = row;
    const kept = collections.filter((name) => !joins.includes(name));
    if (row.change === "add" || row.change === "remove") {
      // The row itself has room for a few of a new one.
      if (collections.length > (row.change === "add" ? 3 : 0))
        facts.push([
          collections.length === 1 ? "Collection" : "Collections",
          names(collections),
        ]);
    } else {
      if (joins.length) facts.push(["Added to", names(joins)]);
      if (leaves.length) facts.push(["Taken out of", names(leaves)]);
      if (kept.length) facts.push(["Stays in", names(kept)]);
    }
    if (row.tags) {
      const [old, now] = row.tags.map((tags) => names(tags ?? []) || "none");
      facts.push(["Tags", `${now}, before: ${old}`]);
    }
    if (row.from && row.change !== "add") facts.push(["From", row.from]);
    if (row.missing)
      facts.push([
        "Program",
        `${short(row.missing, home)} isn't on this computer. The server can't start here until you install it there.`,
      ]);
    if (row.places?.length)
      facts.push([
        "Changes",
        row.places.map((path) => (
          <span key={path} className="block font-mono text-xs leading-5">
            {short(path, home)}
          </span>
        )),
      ]);
  }
  if (!facts.length) return null;
  return (
    <dl className="m-0 grid grid-cols-[max-content_minmax(0,1fr)] gap-x-5 gap-y-1.5 border-t border-line py-2.5 pr-3 pl-7.5 text-[13px] wrap-anywhere [&_dd]:m-0 [&_dd]:text-ink [&_dt]:text-muted">
      {facts.map(([label, value]) => (
        <Fragment key={label}>
          <dt>{label}</dt>
          <dd>{value}</dd>
        </Fragment>
      ))}
    </dl>
  );
}

/** One change. What is in it is only drawn while it's open. */
function Change({
  row,
  incoming,
  members,
  shown,
  look,
  waits,
}: {
  row: SyncRow;
  incoming: boolean;
  members: Member[];
  shown: Shown;
  look: Look;
  waits?: Waits;
}) {
  const { catalog, home } = shown;
  const [open, setOpen] = useState(false);
  const collection = row.kind === "Collection";
  const into = members.filter(({ how }) => !gone(how)).length;
  const detail = [
    collection && into
      ? row.change === "add"
        ? counted(into, "resource")
        : counted(into, "resource") + " added"
      : "",
    collection && row.change !== "add" && members.length > into
      ? counted(members.length - into, "resource") + " taken out"
      : "",
    ...row.detail,
    row.change === "add" && row.collections?.length
      ? "In " + named(row.collections)
      : "",
    row.change === "add" && row.from ? "From " + row.from : "",
    row.omitted ? counted(row.omitted, "file") : "",
    row.places?.length
      ? "Changes " + named(row.places.map((path) => short(path, home)))
      : "",
  ].filter(Boolean);
  const warning =
    incoming && row.kind === "Hook" && row.change !== "remove"
      ? "Runs by itself once deployed"
      : row.missing
        ? "Its program isn't installed here"
        : "";
  const flat = "rounded-none border-x-0 border-b-0";
  const now = row.looks?.[1];
  const held = waits?.held.has(row.key);
  const name = collection
    ? row.name
    : displayName({ name: row.name, kind: row.kind });
  const details = (
    <details
      onToggle={(e) => setOpen(e.currentTarget.open)}
      className={cn(!waits && "border-b border-line last:border-0")}
    >
      <summary
        className={cn(
          "px-3 py-2",
          waits && "pl-9.5",
          held && "[&>*]:opacity-55",
        )}
      >
        {now ? (
          <span className="grid size-7 flex-none place-items-center">
            <CollectionGlyph
              name={row.name}
              icon={now.icon ?? undefined}
              color={now.color ?? undefined}
            />
          </span>
        ) : (
          <Icon kind={row.kind} name={row.name} catalog={catalog} />
        )}
        <span className="min-w-0 flex-1">
          <span className="block truncate">{name}</span>
          {(detail.length > 0 || warning) && (
            <small className="block truncate font-normal">
              {warning && (
                <span className="text-warn">
                  {warning}
                  {detail.length > 0 && ". "}
                </span>
              )}
              {detail.join(". ")}
            </small>
          )}
        </span>
        <small className="flex-none font-normal">
          {collection ? "Collection" : kindName(row.kind)}
        </small>
        <small
          className={cn(
            "w-16 flex-none text-right font-medium",
            row.change === "add" && "text-green",
            row.change === "remove" && "text-danger",
            (row.change === "update" || row.change === "organize") &&
              "text-purple",
          )}
        >
          {row.change === "organize" ? "Moved" : changed[row.change]}
        </small>
      </summary>
      {open && (
        <>
          <About
            row={row}
            incoming={incoming}
            members={members}
            shown={shown}
            waits={waits}
          />
          {row.files?.length ? (
            <FileDifferences files={row.files} className={flat} />
          ) : row.omitted ? (
            <LaterFiles
              look={look}
              list={incoming ? "incoming" : "outgoing"}
              row={row}
              className={flat}
            />
          ) : null}
        </>
      )}
    </details>
  );
  if (!waits) return details;
  return (
    <div className="relative border-b border-line last:border-0">
      <Ticked
        rows={[row]}
        label={"Sync " + name}
        waits={waits}
        className="absolute top-4 left-3 z-1"
      />
      {details}
    </div>
  );
}

/** A list that can be long. The first sync has everything in it. */
function Rows({
  title,
  total,
  tick,
  children,
}: {
  title: string;
  total: number;
  /** A checkbox for all of them. */
  tick?: ReactNode;
  children: (shown: number) => ReactNode;
}) {
  const [shown, show] = useState(step);
  if (!total) return null;
  return (
    <section className="mt-5" aria-label={title}>
      <h3
        className={cn(
          "mt-0 mb-2 flex items-center text-sm text-ink",
          tick && "gap-0 pl-3.25 [&_input]:mr-2.75",
        )}
      >
        {tick}
        {title}
        <em>{total}</em>
      </h3>
      <div className="overflow-hidden rounded-xl border border-line [&>button]:rounded-none [&>button]:border-b-0">
        {children(shown)}
        <ShowMore total={total} shown={shown} show={show} />
      </div>
    </section>
  );
}

const none: Member[] = [];

function Changes({
  title,
  rows,
  ...props
}: {
  title: string;
  rows: SyncRow[];
  incoming: boolean;
  shown: Shown;
  look: Look;
  waits?: Waits;
}) {
  const members = useMemo(() => membersOf(rows), [rows]);
  const { waits } = props;
  return (
    <Rows
      title={title}
      total={rows.length}
      tick={
        waits &&
        rows.length > 1 && (
          <Ticked
            rows={rows}
            label={
              "Sync every change " +
              title.replace("From", "from").replace("To", "to")
            }
            waits={waits}
          />
        )
      }
    >
      {(shown) =>
        rows
          .slice(0, shown)
          .map((row) => (
            <Change
              key={row.key}
              row={row}
              members={
                (row.kind === "Collection" && members.get(row.name)) || none
              }
              {...props}
            />
          ))
      }
    </Rows>
  );
}

/** What takes no part, with the reason. */
export function LeftOut({
  title,
  rows,
  catalog,
}: {
  title: string;
  rows: Skipped[];
  catalog: Catalog;
}) {
  return (
    <Rows title={title} total={rows.length}>
      {(shown) =>
        rows.slice(0, shown).map((row) => (
          <div
            key={row.key}
            className="flex items-center gap-2 border-b border-line px-3 py-2 text-[13px] last:border-0"
          >
            <Icon {...row} catalog={catalog} />
            <span className="min-w-0 flex-1">
              <span className="block truncate font-medium">
                {displayName(row)}
              </span>
              <small className="block">
                <Prose>{row.reason.replace(/\.?$/, ".")}</Prose>
              </small>
            </span>
            <small className="flex-none">{kindName(row.kind)}</small>
          </div>
        ))
      }
    </Rows>
  );
}

function ConflictCard({
  conflict,
  catalog,
  pick,
  choose,
  open,
  look,
}: {
  conflict: SyncConflict;
  catalog: Catalog;
  pick?: Pick;
  choose: (pick: Pick) => void;
  open: boolean;
  look: Look;
}) {
  const [opened, setOpened] = useState(open);
  const name = displayName(conflict);
  const { here, repository } = conflict;
  const [text, options]: [string, [Pick, string][]] = !repository
    ? [
        "Changed here, and taken out of the repository",
        [
          ["here", "Keep it"],
          ["repository", "Take it out"],
        ],
      ]
    : !here
      ? [
          "Taken out here, and changed in the repository",
          [
            ["here", "Leave it out"],
            ["repository", "Get it back"],
          ],
        ]
      : [
          "Changed both here and in the repository",
          [
            ["here", "Keep this computer's"],
            ["repository", "Use the repository's"],
          ],
        ];
  return (
    <article className={cn(card, "mt-2")} data-conflict={conflict.name}>
      <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
        <Icon {...conflict} catalog={catalog} />
        <div className="min-w-0 flex-[1_1_240px]">
          <b className="block text-sm font-medium">{name}</b>
          <small className="block text-xs">{text}</small>
        </div>
        <div className={seg} role="group" aria-label={"Version of " + name}>
          {options.map(([value, label]) => (
            <button
              key={value}
              className={segButton}
              aria-pressed={pick === value}
              onClick={() => choose(value)}
            >
              {label}
            </button>
          ))}
        </div>
      </div>
      <details
        className="mt-1"
        open={open}
        onToggle={(e) => setOpened(e.currentTarget.open)}
      >
        <summary className="w-fit text-xs text-purple">
          {here && repository
            ? "What the repository's version changes"
            : "What is in it"}
        </summary>
        {conflict.omitted ? (
          opened && (
            <LaterFiles
              look={look}
              list="conflicts"
              row={conflict}
              className="max-h-80"
            />
          )
        ) : (
          <FileDifferences files={conflict.files} className="max-h-80" />
        )}
      </details>
    </article>
  );
}

export function GitReview({
  repository,
  plan,
  picks,
  shown,
  look,
  back,
  settle,
  apply,
}: {
  repository: Repository;
  plan: SyncPlan;
  picks: Picks;
  shown: Shown;
  look: Look;
  back: () => void;
  /** Look at the changes again with these versions. */
  settle: (picks: Picks) => void;
  apply: (hold?: Hold) => void;
}) {
  const [chosen, setChosen] = useState(picks);
  const [hold, setHold] = useState<Hold>(plan.hold ?? {});
  const { catalog } = shown;
  const { incoming, outgoing, conflicts, held, skipped, joined, notes } = plan;
  const open = conflicts.filter((c) => !chosen[c.key]).length;
  const insides = useMemo(
    () => ({
      incoming: changesIn(plan.incoming),
      outgoing: changesIn(plan.outgoing),
    }),
    [plan],
  );
  const waitsOf = (side: keyof typeof insides): Waits | undefined => {
    if (!plan.hold) return;
    const held = new Set(hold[side]);
    const within = insides[side];
    return {
      held,
      within,
      toggle: (rows, on) => {
        const keys = toggled(plan[side], within, held, rows, on);
        setHold({ ...hold, [side]: [...keys] });
      },
    };
  };
  const get = going(incoming, hold.incoming ?? []).length;
  const send = going(outgoing, hold.outgoing ?? []).length;
  const waiting = incoming.length + outgoing.length - get - send;
  const parts = [
    get && counted(get, "change") + " to get",
    send && (get ? send : counted(send, "change")) + " to send",
  ].filter(Boolean);
  const kept = sameHold(hold, plan.hold ?? {});
  return (
    <>
      <button className={goBack} onClick={back}>
        <ArrowLeft />
        Back to repositories
      </button>
      <h2 className="mb-1.5">Sync with {repository.name}</h2>
      {conflicts.length > 0 ? (
        <>
          <p className={lead}>
            {conflicts.length === 1
              ? conflicts[0].kind === "Note"
                ? "One note"
                : conflicts[0].kind === "Config"
                  ? "The config"
                  : "One resource"
              : "Some things"}{" "}
            changed on both sides. Choose which version to keep, then review
            every change.
          </p>
          {conflicts.map((conflict) => (
            <ConflictCard
              key={conflict.key}
              conflict={conflict}
              catalog={catalog}
              pick={chosen[conflict.key]}
              choose={(pick) => setChosen({ ...chosen, [conflict.key]: pick })}
              open={conflicts.length === 1}
              look={look}
            />
          ))}
          <Footer>
            <button
              className={primary}
              disabled={open > 0}
              onClick={() => settle(chosen)}
            >
              {open ? counted(open, "version") + " to choose" : "Continue"}
            </button>
          </Footer>
        </>
      ) : (
        <>
          <p className={lead}>
            {parts.length > 0
              ? parts.join(" and ") +
                (waiting ? `, and ${waiting} on hold` : "")
              : "Everything new is on hold"}
            .{" "}
            {plan.hold &&
              "Untick a change to leave it out. It stays on hold in later syncs until you tick it again. "}
            Changes to files on this computer go in History, where you can undo
            them. Nothing is deployed.
          </p>
          {joined.length > 0 && (
            <p className={cn(change, "mb-0")}>
              The repository has {named(joined)} as well. Syncing brings them
              together.
            </p>
          )}
          <Changes
            title="From the repository"
            rows={incoming}
            incoming
            shown={shown}
            look={look}
            waits={waitsOf("incoming")}
          />
          <Changes
            title="To the repository"
            rows={outgoing}
            incoming={false}
            shown={shown}
            look={look}
            waits={waitsOf("outgoing")}
          />
          <LeftOut
            title="Stays on this computer"
            rows={held}
            catalog={catalog}
          />
          <LeftOut
            title="Can't be read in the repository"
            rows={skipped}
            catalog={catalog}
          />
          {notes?.map((text) => (
            <p key={text} className="mt-3 mb-0 text-sm text-muted">
              {text}.
            </p>
          ))}
          <Footer>
            <button
              className={primary}
              disabled={!get && !send && kept}
              onClick={() => apply(plan.hold && hold)}
            >
              {get && send
                ? "Sync " + counted(get + send, "change")
                : get
                  ? "Get " + counted(get, "change")
                  : send
                    ? "Send " + counted(send, "change")
                    : kept
                      ? "Nothing to sync"
                      : "Keep on hold"}
            </button>
          </Footer>
        </>
      )}
    </>
  );
}
