import { Check, FolderOpen, RefreshCw } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { short } from "../app/navigation";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import { Prose } from "../components/Prose";
import { resolveIcon } from "../components/resources/icons";
import { Glyph, MemberIcon } from "../components/resources/ResourceIcon";
import {
  alert,
  change,
  cn,
  empty,
  eyebrow,
  outline,
  placeholder,
  primary,
} from "../components/ui";
import { call } from "../lib/hosts";
import { kindName } from "../lib/kinds";
import { toggle, type Catalog, type Resource } from "../lib/types";
import { tokenCount } from "../library/activity";
import { useHarnesses } from "../settings/preferences";
import { DeploymentReview } from "./DeploymentReview";
import { changeCount } from "./PlannedChanges";
import { startReview, type Review } from "./reviews";
import type { Station } from "./stations";
import { lead, stagedBar } from "./styles";
import {
  arranged,
  begin,
  changes,
  deployments,
  nameOfFolder,
  weight,
  type Offered,
  type Plan,
  type Report,
  type Suggestion,
  type Technology,
} from "./suggestions";

const list = new Intl.ListFormat("en");
const compact = new Intl.NumberFormat("en", { notation: "compact" });
const resources = (n: number) => n + (n === 1 ? " resource" : " resources");

/** Picks what suits each project from the library. */
export function Suggestions({
  station,
  addProject,
  find,
  setBusy,
  changed,
  setReceipt,
}: {
  station: Station;
  addProject: () => void;
  /** Searches Discover for something the library doesn't have. */
  find: (query: string) => void;
  setBusy: (busy: boolean) => void;
  changed: (station: Station) => void;
  setReceipt: (text: string) => void;
}) {
  const { machine, data } = station;
  const [report, setReport] = useState<Report>();
  const [asking, setAsking] = useState(false);
  const [plans, setPlans] = useState<Record<string, Plan>>({});
  const [chosen, setChosen] = useState<string[]>([]);
  const [shown, setShown] = useState<string>();
  const [review, setReview] = useState<Review>();
  const [error, setError] = useState("");
  const version = useRef(data.version);
  version.current = data.version;

  useEffect(() => {
    let active = true;
    async function read() {
      const ask = (online: boolean) =>
        call<Report>(machine, { action: "suggest", folders: null, online });
      // What is in the library comes first. How often others installed it
      // takes a while, and a few answers come with each request.
      let next = await ask(false);
      if (!active) return;
      setReport(next);
      setAsking(next.waiting > 0);
      while (next.waiting > 0) {
        const { waiting } = next;
        next = await ask(true);
        if (!active) return;
        setReport(next);
        if (next.waiting >= waiting) break;
      }
      setAsking(false);
    }
    read().catch((e) => {
      if (!active) return;
      setAsking(false);
      setError(String(e));
    });
    return () => {
      active = false;
    };
  }, [data.version]);

  if (review)
    return (
      <DeploymentReview
        plans={[review]}
        changed={changed}
        setBusy={setBusy}
        applied={([review]) => {
          const n = changeCount(review);
          setReport(undefined);
          setPlans({});
          setChosen([]);
          setReview(undefined);
          setReceipt(
            `Applied ${n === 1 ? "1 change" : n + " changes"}. You can undo this in History.`,
          );
        }}
        back={() => setReview(undefined)}
      />
    );
  const message = error && (
    <p role="alert" className={alert}>
      <Prose>{error}</Prose>
    </p>
  );
  if (!report)
    return (
      message || (
        <p
          role="status"
          className={cn(change, "flex items-center gap-2.25 text-sm")}
        >
          <RefreshCw className="size-3.75 animate-spin text-purple" />
          Reading your projects…
        </p>
      )
    );
  const { projects } = report;
  if (!projects.length)
    return (
      <div className={empty}>
        <FolderOpen />
        <h2>No projects yet</h2>
        <p>
          Add the folder of a project. RigRune reads what it uses and picks
          resources for it from your library.
        </p>
        <button className={primary} onClick={addProject}>
          Add project
        </button>
      </div>
    );

  const planOf = (p: Suggestion) => plans[p.folder] ?? begin(p);
  const size = (p: Suggestion) => {
    const { add, remove } = changes(p, planOf(p));
    return Object.keys(add).length + remove.length;
  };
  const open = projects.find((p) => p.folder === shown) ?? projects[0];
  const picked = projects.filter((p) => chosen.includes(p.folder));
  const going = (picked.length ? picked : [open]).filter(
    (p) => deployments(station, p, planOf(p)).length || size(p),
  );
  const set = (project: Suggestion, next: Partial<Plan>) =>
    setPlans((prev) => ({
      ...prev,
      [project.folder]: { ...planOf(project), ...next },
    }));

  async function check() {
    setBusy(true);
    setReceipt("");
    setError("");
    try {
      setReview(
        await startReview(station, {
          action: "batch",
          version: version.current,
          rows: going.flatMap((p) => deployments(station, p, planOf(p))),
          projects: going.map((p) => arranged(p, planOf(p))),
        }),
      );
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }
  const sections = [
    { title: "Your projects", rows: projects.filter((p) => p.known) },
    { title: "Found on this machine", rows: projects.filter((p) => !p.known) },
  ].filter(({ rows }) => rows.length);
  const total = going.reduce((n, p) => n + size(p), 0);
  return (
    <>
      <h2 className="mt-0">Suggestions for your projects</h2>
      <p className={lead}>
        RigRune read what each project uses and picked what suits it from your
        library. Each project gets a collection of its own.
      </p>
      {message}
      <div className="grid grid-cols-[230px_minmax(0,1fr)] items-start gap-6 max-[1100px]:grid-cols-[190px_minmax(0,1fr)] max-[1100px]:gap-4 max-[860px]:grid-cols-1">
        <nav
          aria-label="Projects"
          className="sticky top-19 min-w-0 space-y-4 max-[860px]:static"
        >
          {sections.map(({ title, rows }) => (
            <div key={title} className="space-y-0.5">
              {sections.length > 1 && (
                <h3 className={cn(eyebrow, "mt-0 mb-1.5")}>{title}</h3>
              )}
              {rows.map((p) => (
                <ProjectRow
                  key={p.folder}
                  project={p}
                  title={
                    projects.filter(
                      (o) => nameOfFolder(o.folder) === nameOfFolder(p.folder),
                    ).length > 1
                      ? short(p.folder, data.home)
                      : nameOfFolder(p.folder)
                  }
                  path={short(p.folder, data.home)}
                  size={size(p)}
                  open={p === open}
                  ticked={chosen.includes(p.folder)}
                  tick={() => setChosen(toggle(chosen, p.folder))}
                  show={() => setShown(p.folder)}
                />
              ))}
            </div>
          ))}
        </nav>
        <Project
          key={open.folder}
          station={station}
          project={open}
          plan={planOf(open)}
          set={(next) => set(open, next)}
          asking={asking}
          find={find}
        />
      </div>
      <div className={stagedBar}>
        <span className="min-w-0 flex-[1_1_200px] text-sm text-muted">
          {!going.length
            ? picked.length > 1
              ? "Nothing changes in these projects."
              : `Nothing changes in ${nameOfFolder((picked[0] ?? open).folder)}.`
            : going.length > 1
              ? `${list.format(going.map((p) => nameOfFolder(p.folder)))}`
              : `${resources(planOf(going[0]).ticked.length)} in ${going[0].group}`}
        </span>
        {picked.length > 0 && (
          <button onClick={() => setChosen([])}>Clear selection</button>
        )}
        <button
          className={primary}
          disabled={!going.length || !going.some((p) => size(p) || total === 0)}
          onClick={check}
        >
          Review{" "}
          {going.length > 1
            ? going.length + " projects"
            : nameOfFolder((going[0] ?? picked[0] ?? open).folder)}
        </button>
      </div>
    </>
  );
}

function ProjectRow({
  project,
  title,
  path,
  size,
  open,
  ticked,
  tick,
  show,
}: {
  project: Suggestion;
  title: string;
  path: string;
  size: number;
  open: boolean;
  ticked: boolean;
  tick: () => void;
  show: () => void;
}) {
  const names = project.technologies.map((t) => t.name);
  return (
    <div
      className={cn(
        "flex items-center gap-2 rounded-lg pl-2.5 hover:bg-bg",
        open && "bg-pale hover:bg-pale",
      )}
    >
      <input
        type="checkbox"
        aria-label={"Include " + title}
        checked={ticked}
        onChange={tick}
      />
      <button
        className="min-w-0 flex-1 justify-start gap-2 px-1.5 py-2 text-left hover:bg-transparent"
        aria-current={open}
        title={path}
        onClick={show}
      >
        <span className="min-w-0 flex-1">
          <span className="block truncate font-medium text-ink">{title}</span>
          <small className="block truncate text-xs font-normal text-muted">
            {names.length ? names.join(", ") : "Nothing recognised"}
          </small>
        </span>
        {size > 0 ? (
          <span className="flex-none text-xs text-purple">{size} new</span>
        ) : (
          project.reviewed && (
            <Check aria-label="Set up" className="size-3.75 text-green" />
          )
        )}
      </button>
    </div>
  );
}

function Project({
  station: { data },
  project,
  plan,
  set,
  asking,
  find,
}: {
  station: Station;
  project: Suggestion;
  plan: Plan;
  set: (next: Partial<Plan>) => void;
  asking: boolean;
  find: (query: string) => void;
}) {
  const { visible } = useHarnesses(data.harnesses);
  const { folder, technologies, members } = project;
  const { ticked, harnesses } = plan;
  const items = new Map(data.inventory.items.map((r) => [r.id, r]));
  const offered = new Set(
    technologies.flatMap((t) => t.items.map((i) => i.id)),
  );
  const others = members.filter((m) => !offered.has(m.id));
  // What is suggested comes first, and then what there may be more about.
  const about = [
    ...technologies.filter((t) => t.pick),
    ...technologies.filter((t) => !t.pick && t.items.length),
  ];
  const missing = technologies.filter((t) => !t.items.length);
  const loads = weight(project, plan).filter(({ tokens }) => tokens > 0);
  const tick = (id: string) => set({ ticked: toggle(ticked, id) });
  return (
    <section aria-label={nameOfFolder(folder)} className="min-w-0">
      <div className="flex flex-wrap items-baseline gap-x-2.5">
        <h3 className="m-0 text-md text-ink">{nameOfFolder(folder)}</h3>
        <code className="text-xs text-muted">{short(folder, data.home)}</code>
        {asking && (
          <span
            role="status"
            className="ml-auto inline-flex items-center gap-1.75 text-xs text-muted"
          >
            <RefreshCw className="size-3.25 animate-spin" />
            Checking installs on skills.sh
          </span>
        )}
      </div>
      <div
        role="group"
        aria-label="Deploy to"
        className="mt-3 mb-2 flex flex-wrap items-center gap-1.5"
      >
        <span className="mr-1 text-sm font-medium">Deploy to</span>
        {visible.map(({ name }) => (
          <button
            key={name}
            className={cn(
              outline,
              "min-h-7.5 gap-1.5 px-2.25 text-xs text-muted aria-pressed:border-purple aria-pressed:bg-pale aria-pressed:text-ink",
            )}
            aria-pressed={harnesses.includes(name)}
            onClick={() => set({ harnesses: toggle(harnesses, name) })}
          >
            <HarnessLogo name={name} className="size-4" />
            {name}
          </button>
        ))}
      </div>
      <p className="mt-0 mb-3 min-h-5 text-sm text-muted">
        {!harnesses.length
          ? "Choose at least one harness."
          : loads.length > 0 &&
            `Takes about ${list.format(loads.map(({ harness, tokens }) => `${tokenCount(tokens)} tokens in ${harness}`))} at the start of a session.`}
      </p>
      {about.length > 0 && (
        <div className="overflow-hidden rounded-xl border border-line">
          {about.map((t) => (
            <TechnologyRow
              key={t.term}
              technology={t}
              harnesses={harnesses}
              ticked={ticked}
              tick={tick}
              items={items}
              catalog={data.catalog}
            />
          ))}
        </div>
      )}
      {!technologies.length && (
        <p className={cn(change, placeholder)}>
          RigRune found no package files or code here that it knows.
        </p>
      )}
      {others.length > 0 && (
        <>
          <h3 className={cn(eyebrow, "mt-5 mb-1.5")}>
            Also in {project.group}
          </h3>
          <div className="overflow-hidden rounded-xl border border-line px-3.5 py-1.5">
            {others.map((m) => (
              <Item
                key={m.id}
                item={m}
                note={
                  m.gone
                    ? "The project no longer uses what this was for"
                    : m.own
                      ? undefined
                      : "Comes from another collection or a filter"
                }
                resource={items.get(m.id)}
                catalog={data.catalog}
                ticked={ticked.includes(m.id)}
                tick={m.own ? () => tick(m.id) : undefined}
              />
            ))}
          </div>
        </>
      )}
      {missing.length > 0 && (
        <div className="mt-4 flex flex-wrap items-center gap-1.5 text-sm text-muted">
          <span className="mr-1">Not in your library. Find in Discover:</span>
          {missing.map((t) => (
            <button
              key={t.term}
              className={cn(outline, "min-h-7.5 px-2.25 text-xs")}
              title={evidence(t)}
              onClick={() => find(t.name)}
            >
              {t.name}
            </button>
          ))}
        </div>
      )}
    </section>
  );
}

const evidence = ({ what, file }: Technology) =>
  what && file ? `${what} in ${file}` : what || file;

function TechnologyRow({
  technology,
  harnesses,
  ticked,
  tick,
  items,
  catalog,
}: {
  technology: Technology;
  harnesses: string[];
  ticked: string[];
  tick: (id: string) => void;
  items: Map<string, Resource>;
  catalog: Catalog;
}) {
  const [all, setAll] = useState(false);
  const { name, pick, seen } = technology;
  const icon = resolveIcon({ name, kind: "Skill" });
  const there = ({ have }: Offered) =>
    harnesses.filter((h) => have.includes(h));
  const covering = technology.items.find(
    (i) => harnesses.length > 0 && there(i).length === harnesses.length,
  );
  const first = technology.items.filter(
    (i) => ticked.includes(i.id) || i.id === (pick ?? covering?.id),
  );
  const shown = all ? technology.items : first;
  const left = technology.items.length - first.length;
  return (
    <div className="grid grid-cols-[185px_minmax(0,1fr)_auto] items-start gap-x-4 border-b border-line py-2 pr-2 pl-3.5 last:border-b-0 max-[1100px]:grid-cols-[140px_minmax(0,1fr)_auto] max-[860px]:grid-cols-[minmax(0,1fr)_auto] max-[860px]:[&>div]:col-span-full">
      <div className="flex min-w-0 gap-2.25 pt-1.25">
        <span
          aria-hidden="true"
          className="grid size-5 flex-none place-items-center text-muted [&>*]:size-full"
        >
          <Glyph key={icon.index} index={icon.index} color={icon.color} />
        </span>
        <div className="min-w-0">
          <b className="block font-medium">{name}</b>
          <small className="block text-xs wrap-anywhere text-muted">
            {evidence(technology)}
          </small>
        </div>
      </div>
      <div className="min-w-0">
        {shown.map((item) => (
          <Item
            key={item.id}
            item={item}
            note={
              ticked.includes(item.id) || !there(item).length
                ? undefined
                : there(item).length === harnesses.length
                  ? "Already loads in this project"
                  : `Already loads in ${list.format(there(item))}`
            }
            resource={items.get(item.id)}
            catalog={catalog}
            ticked={ticked.includes(item.id)}
            tick={() => tick(item.id)}
          />
        ))}
        {!shown.length && (
          <p className="my-1 text-sm text-muted">
            {seen
              ? "You left this out before."
              : "Your library has nothing that covers this as a whole."}
          </p>
        )}
      </div>
      {left > 0 && (
        <button
          className="mt-0.5 h-7 px-2 py-0 text-xs text-muted hover:text-ink"
          aria-expanded={all}
          onClick={() => setAll(!all)}
        >
          {all
            ? "Show less"
            : first.length
              ? `${left} more`
              : `Show ${left} related`}
        </button>
      )}
    </div>
  );
}

function Item({
  item,
  note,
  resource,
  catalog,
  ticked,
  tick,
}: {
  item: Pick<Offered, "id" | "kind" | "name" | "description"> &
    Partial<Pick<Offered, "from" | "installs">>;
  note?: string;
  resource?: Resource;
  catalog: Catalog;
  ticked: boolean;
  tick?: () => void;
}) {
  const facts = [
    item.kind !== "Skill" && kindName(item.kind),
    item.from,
    item.installs && compact.format(item.installs) + " installs",
  ].filter(Boolean);
  return (
    <label className="m-0! flex! cursor-pointer items-start gap-2.25 py-1.25 font-normal!">
      <input
        type="checkbox"
        className="mt-1.25"
        checked={ticked}
        disabled={!tick}
        onChange={tick}
      />
      <MemberIcon item={resource} catalog={catalog} />
      <span className="min-w-0 flex-1">
        <span className="flex flex-wrap items-baseline gap-x-2.5">
          <span className="font-medium text-ink">{item.name}</span>
          {facts.map((fact) => (
            <small key={String(fact)} className="text-xs text-muted">
              {fact}
            </small>
          ))}
        </span>
        <small
          className="line-clamp-1 text-xs text-muted"
          title={item.description}
        >
          {item.description}
        </small>
        {note && <small className="block text-xs text-purple">{note}</small>}
      </span>
    </label>
  );
}
