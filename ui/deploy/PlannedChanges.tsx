import { Prose } from "../components/Prose";
import { CircleAlert } from "lucide-react";
import { short } from "../app/navigation";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import { alert, cn } from "../components/ui";
import type { Assignment, Target } from "../lib/types";
import { Conflicts } from "./Conflicts";
import { problems, type Decisions, type Review } from "./reviews";

const actions: Record<string, [string, string]> = {
  Enable: ["Deploy", "text-green"],
  Disable: ["Remove", "text-danger"],
  Refresh: ["Update", "text-purple"],
  Skip: ["No changes", "text-muted"],
};

/** What a review found: open problems, choices to make and the changes. */
export function ReviewedPlan({
  review,
  choose,
  applied = false,
}: {
  review: Review;
  choose: (decisions: Decisions) => void;
  applied?: boolean;
}) {
  const { station } = review;
  const { home } = station.data;
  const sections = grouped(review);
  const n = count(sections);
  return (
    <>
      {problems(review).map((text, i) => (
        <p key={i} role="alert" className={cn(alert, "my-2")}>
          <Prose>
            {compact(text, home).replaceAll(" · " + home, " · Home")}
          </Prose>
        </p>
      ))}
      {!applied && <Conflicts review={review} choose={choose} />}
      {sections.length > 0 && (
        <details className="mt-3" open={!applied}>
          <summary className="w-fit text-purple">
            {n === 1 ? "1 change" : n + " changes"}
          </summary>
          <ul
            aria-label="Planned changes"
            className="mt-3 mb-0 min-w-0 list-none divide-y divide-line overflow-hidden rounded-lg border border-line p-0 text-sm leading-normal wrap-anywhere"
          >
            {sections.map((section, i) => (
              <Destination key={i} section={section} home={home} />
            ))}
          </ul>
        </details>
      )}
    </>
  );
}

type Line = { kind: string; text: string };
type Section = {
  target?: Target;
  action?: string;
  changes: Line[];
  /** What stays the same, and who else could read it. */
  notes: Line[];
};
// A resource left out or reaching further than asked comes before the rest.
const attention =
  /^(No questions|No sandbox|Not ready|Left out|Source missing|Loses skill|Duplicate skill|Not carried over|Not changed|Tool limits removed|Wider match|Also visible|Check imports|Still applies|Stops reading|Stop updating|Left in place|Linked file|Linked folder|Don't commit|Shown in Git)$/;
const routine =
  /^(Keep|Already there|Already read|Shared|Same copy|Possible readers of .*)$/;

const compact = (text: string, home: string) =>
  text
    .replaceAll(home + "/", "~/")
    .replace(/\S*\/bundles\/[0-9a-f]{64}\/\.mcp\.json/g, "your library")
    // Library folders are named by digest.
    .replace(/(\/bundles\/[0-9a-f]{8})[0-9a-f]{56}/g, "$1…");

const count = (sections: Section[]) =>
  sections
    .flatMap((s) => s.changes)
    .filter(
      ({ kind }) =>
        !attention.test(kind) && !/^(Files|Note|Hidden from Git)$/.test(kind),
    ).length;
export const changeCount = (review: Review) => count(grouped(review));

function targets(
  payload: Review["payload"],
  assignments: Assignment[],
): Target[] {
  if (payload.action === "batch") return payload.rows.map((r) => r.target);
  if (payload.action !== "cleanup") return [];
  const kept = new Set(Object.values(payload.keep).flat());
  return [
    ...[...kept].map((harness) => ({
      group: payload.group,
      harness,
      project: null,
    })),
    // Other collections that relied on the shared folder.
    ...assignments.map((a) => a.target),
  ];
}

/** The review's lines, grouped under the destination they belong to. */
function grouped({ station, payload, plan }: Review) {
  // Match the entire batch heading. Collection names and paths can also contain dots.
  const destinations = new Map(
    targets(payload, station.data.assignments).map((target) => [
      [target.group, target.harness, target.project ?? station.data.home].join(
        " · ",
      ),
      target,
    ]),
  );
  const sections: Section[] = [];
  for (const message of plan.changes) {
    const split = message.indexOf(" · ");
    const kind = split < 0 ? "" : message.slice(0, split);
    const detail = split < 0 ? message : message.slice(split + 3);
    const target = destinations.get(detail);
    if (target && actions[kind]) {
      sections.push({ target, action: kind, changes: [], notes: [] });
      continue;
    }
    if (!sections.length) sections.push({ changes: [], notes: [] });
    const { changes, notes } = sections.at(-1)!;
    // The source review reminder appears once above the plan.
    const text =
      kind === "MCP" || kind === "Hook"
        ? detail.replace(/\. Review the source before enabling$/, "")
        : detail;
    (routine.test(kind) ? notes : changes).push({ kind, text });
  }
  // The Config page shows what a harness can't do before anything is chosen.
  const rank = ({ kind }: Line) =>
    kind === "Left out" && payload.action === "config"
      ? 2
      : attention.test(kind)
        ? 0
        : 1;
  for (const { changes } of sections) changes.sort((a, b) => rank(a) - rank(b));
  return sections;
}

function Destination({ section, home }: { section: Section; home: string }) {
  const { target, action, changes, notes } = section;
  const [name, tone] = actions[action ?? ""] ?? [];
  return (
    <>
      {target && (
        <li className="flex flex-wrap items-center gap-x-2.5 gap-y-1 bg-bg px-3 py-2.5">
          <HarnessLogo name={target.harness} className="size-4.5" />
          <strong>{target.harness}</strong>
          <span>{target.group}</span>
          <span className="text-muted" title={target.project ?? undefined}>
            {target.project ? short(target.project, home) : "Home"}
          </span>
          <span className={cn("ml-auto text-xs font-semibold", tone)}>
            {name}
          </span>
        </li>
      )}
      {bundled(changes).map((lines, i) => {
        const skills = lines.length === 1 && listed(lines[0]);
        return (
          <li key={i} className="px-3 py-1.5">
            {skills ? (
              <Names kind={lines[0].kind} {...skills} />
            ) : lines.length === 1 ? (
              <PlannedLine line={lines[0]} home={home} />
            ) : (
              <Bundle lines={lines} home={home} />
            )}
          </li>
        );
      })}
      {notes.length > 0 && (
        <li>
          <details>
            <summary className="px-3 py-1.5 text-xs text-muted">
              {notes.every((line) => line.kind === "Keep")
                ? notes.length + " unchanged"
                : notes.length === 1
                  ? "1 note"
                  : notes.length + " notes"}
            </summary>
            <div className="grid gap-2 px-3 pt-1 pb-2.5">
              {notes.map((line, i) => (
                <PlannedLine key={i} line={line} home={home} />
              ))}
            </div>
          </details>
        </li>
      )}
    </>
  );
}

/** Where a line puts something: the folder, and the name in it. */
function destinationOf({ kind, text }: Line) {
  const [first, second = ""] = text.split(" → ");
  const path =
    kind === "Live link"
      ? first
      : kind === "Copy"
        ? second
        : kind === "Remove"
          ? text.split(". A backup")[0]
          : "";
  const at = path.lastIndexOf("/");
  return at > 0 && { folder: path.slice(0, at), name: path.slice(at + 1) };
}
/** A few lines read well one by one. More of them in one folder go together. */
const few = 5;
function bundled(changes: Line[]) {
  const all = new Map<string, Line[]>();
  changes.forEach((line, i) => {
    const to = destinationOf(line);
    const key = to ? line.kind + "\n" + to.folder : String(i);
    all.set(key, [...(all.get(key) ?? []), line]);
  });
  return [...all.values()].flatMap((lines) =>
    lines.length > few ? [lines] : lines.map((line) => [line]),
  );
}

/** The skills that a harness stops or starts showing, if they are many. */
function listed({ kind, text }: Line) {
  const at = text.indexOf(": ");
  if (!/^(Hide|Show)$/.test(kind) || at < 0) return;
  const names = text.slice(at + 2);
  if (names.split(", ").length > few)
    return { about: text.slice(0, at), names };
}

/** Two lines of names. All of them show when it is open. */
function Names({
  kind,
  about,
  names,
}: {
  kind: string;
  about: string;
  names: string;
}) {
  return (
    <details className="group">
      <summary className={bundle}>
        <span className={columns}>
          <span className="font-medium">{kind}</span>
          <span className="text-muted">
            {about}
            <span className="line-clamp-2 text-xs group-open:line-clamp-none">
              {names}
            </span>
          </span>
        </span>
      </summary>
    </details>
  );
}

const bundle = "flex items-start gap-3 p-0 before:order-1 before:mt-1.5";
const columns =
  "grid min-w-0 flex-1 grid-cols-[min(28%,9rem)_minmax(0,1fr)] gap-x-3";

function Bundle({ lines, home }: { lines: Line[]; home: string }) {
  const all = lines.map((line) => destinationOf(line));
  const folder = all[0] ? all[0].folder : "";
  return (
    <details>
      <summary className={bundle}>
        <span className={columns}>
          <span className="font-medium">{lines[0].kind}</span>
          <span className="text-muted">
            {lines.length} in {compact(folder, home)}
            <span className="line-clamp-2 text-xs">
              {all.map((to) => to && to.name).join(", ")}
            </span>
          </span>
        </span>
      </summary>
      <div className="mt-1.5 grid gap-1.5 border-t border-hairline pt-1.5 text-xs">
        {lines.map((line, i) => (
          <PlannedLine key={i} line={line} home={home} />
        ))}
      </div>
    </details>
  );
}

function PlannedLine({
  line: { kind, text },
  home,
}: {
  line: Line;
  home: string;
}) {
  const warn = attention.test(kind);
  const shown = compact(text, home);
  return (
    <div
      className={cn(
        kind && "grid grid-cols-[min(28%,9rem)_minmax(0,1fr)] gap-x-3",
      )}
    >
      {kind && (
        <span
          className={cn(
            "font-medium",
            warn && "flex items-start gap-1.5 text-warn",
          )}
        >
          {warn && <CircleAlert className="mt-0.75 size-3.5" />}
          {kind}
        </span>
      )}
      <span className="text-muted" title={shown === text ? undefined : text}>
        <Prose>{shown}</Prose>
      </span>
    </div>
  );
}
