import { ArrowLeft, NotebookPen, SlidersHorizontal } from "lucide-react";
import { useState, type ReactNode } from "react";
import { CollectionFolder } from "../components/CollectionFolder";
import { FileDifferences } from "../components/FileDifferences";
import { Prose } from "../components/Prose";
import { ShowMore, step } from "../components/ShowMore";
import { ResourceIcon } from "../components/resources/ResourceIcon";
import { resolveIcon } from "../components/resources/icons";
import { change, cn, goBack, primary, seg, segButton } from "../components/ui";
import { short } from "../app/navigation";
import { displayName, kindName } from "../lib/kinds";
import type { Catalog, Resource } from "../lib/types";
import {
  counted,
  named,
  type Picks,
  type Pick,
  type Repository,
  type Skipped,
  type SyncConflict,
  type SyncPlan,
  type SyncRow,
} from "./git";
import { card, lead } from "./styles";
import { Footer } from "./TransferReview";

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

/** One change. Its files are only drawn while they are open. */
function Change({
  row,
  incoming,
  shown: { catalog, home },
}: {
  row: SyncRow;
  incoming: boolean;
  shown: Shown;
}) {
  const [open, setOpen] = useState(false);
  const collection = row.kind === "Collection";
  const detail = [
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
  const runs = incoming && row.kind === "Hook" && row.change !== "remove";
  const files = row.files ?? [];
  const line = (
    <>
      <Icon kind={row.kind} name={row.name} catalog={catalog} />
      <span className="min-w-0 flex-1">
        <span className="block truncate">
          {collection
            ? row.name
            : displayName({ name: row.name, kind: row.kind })}
        </span>
        {(detail.length > 0 || runs) && (
          <small
            className="block truncate font-normal"
            title={detail.join("\n")}
          >
            {runs && (
              <span className="text-warn">
                Runs by itself once deployed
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
    </>
  );
  if (!files.length)
    return (
      <div className="flex items-center gap-2 border-b border-line py-2 pr-3 pl-7.5 text-[13px] font-medium last:border-0">
        {line}
      </div>
    );
  return (
    <details
      onToggle={(e) => setOpen(e.currentTarget.open)}
      className="border-b border-line last:border-0"
    >
      <summary className="px-3 py-2">{line}</summary>
      {open && (
        <FileDifferences
          files={files}
          className="rounded-none border-x-0 border-b-0"
        />
      )}
    </details>
  );
}

/** A list that can be long. The first sync has everything in it. */
function Rows({
  title,
  total,
  children,
}: {
  title: string;
  total: number;
  children: (shown: number) => ReactNode;
}) {
  const [shown, show] = useState(step);
  if (!total) return null;
  return (
    <section className="mt-5" aria-label={title}>
      <h3 className="mt-0 mb-2 text-sm text-ink">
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

function Changes({
  title,
  rows,
  ...props
}: {
  title: string;
  rows: SyncRow[];
  incoming: boolean;
  shown: Shown;
}) {
  return (
    <Rows title={title} total={rows.length}>
      {(shown) =>
        rows
          .slice(0, shown)
          .map((row) => <Change key={row.key} row={row} {...props} />)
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
}: {
  conflict: SyncConflict;
  catalog: Catalog;
  pick?: Pick;
  choose: (pick: Pick) => void;
  open: boolean;
}) {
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
      <details className="mt-1" open={open}>
        <summary className="w-fit text-xs text-purple">
          {here && repository
            ? "What the repository's version changes"
            : "What is in it"}
        </summary>
        {conflict.omitted ? (
          <small>
            {counted(conflict.omitted, "file")}, too many to show here.
          </small>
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
  back,
  settle,
  apply,
}: {
  repository: Repository;
  plan: SyncPlan;
  picks: Picks;
  shown: Shown;
  back: () => void;
  /** Look at the changes again with these versions. */
  settle: (picks: Picks) => void;
  apply: () => void;
}) {
  const [chosen, setChosen] = useState(picks);
  const { catalog } = shown;
  const { incoming, outgoing, conflicts, held, skipped, joined, notes } = plan;
  const open = conflicts.filter((c) => !chosen[c.key]).length;
  const parts = [
    incoming.length && counted(incoming.length, "change") + " to get",
    outgoing.length &&
      (incoming.length ? outgoing.length : counted(outgoing.length, "change")) +
        " to send",
  ].filter(Boolean);
  return (
    <>
      <button className={goBack} onClick={back}>
        <ArrowLeft />
        Back to repositories
      </button>
      <h2>Sync with {repository.name}</h2>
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
            {parts.join(" and ")}. Changes to files on this computer go in
            History, where you can undo them. Nothing is deployed.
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
          />
          <Changes
            title="To the repository"
            rows={outgoing}
            incoming={false}
            shown={shown}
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
            <button className={primary} onClick={apply}>
              {outgoing.length === 0
                ? "Get " + counted(incoming.length, "change")
                : incoming.length === 0
                  ? "Send " + counted(outgoing.length, "change")
                  : "Sync " +
                    counted(incoming.length + outgoing.length, "change")}
            </button>
          </Footer>
        </>
      )}
    </>
  );
}
