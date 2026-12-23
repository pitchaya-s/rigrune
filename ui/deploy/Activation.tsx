import { SelectField } from "../components/FilterMenu";
import { MemberIcon } from "../components/resources/ResourceIcon";
import { useHarnesses } from "../settings/preferences";
import { useState } from "react";
import { CheckCircle2, ChevronRight, RefreshCw } from "lucide-react";
import {
  assignmentSkills,
  toggle,
  type Assignment,
  type Snapshot,
  type Target,
} from "../lib/types";
import { short } from "../app/navigation";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import {
  adopt as adoptLabel,
  alert,
  change,
  cn,
  field,
  member,
  memberSummary,
  members as memberList,
  option,
  outline,
  primary,
} from "../components/ui";
import { runsCode } from "./DeploymentReview";
import { adoptable, destinations } from "./destinations";
import { ReviewedPlan } from "./PlannedChanges";
import {
  ready,
  startReview,
  undecided,
  useAnswers,
  type Review,
} from "./reviews";
import { label, type Station } from "./stations";

function membership(
  memberships: Snapshot["memberships"],
  group: string,
  active?: Assignment,
  overrides?: string[],
) {
  const members = Object.keys(memberships[group] ?? {});
  const { current, duplicates } = assignmentSkills(active);
  const excluded =
    overrides ??
    active?.excluded ??
    (active ? members.filter((id) => !current.has(id)) : []);
  const omitted = new Set(excluded);
  const desired = new Set(members.filter((id) => !omitted.has(id)));
  const added = [...desired].filter((id) => !current.has(id));
  // A copy of a skill read from another folder goes on the next update.
  const removed = [
    ...[...current].filter((id) => !desired.has(id)),
    ...duplicates.filter((id) => desired.has(id)),
  ];
  return { members, excluded, desired, current, added, removed };
}

export function AssignmentRow({
  assignment,
  memberships,
  open,
  className,
}: {
  assignment: Assignment;
  memberships: Snapshot["memberships"];
  open: (target: Target) => void;
  className?: string;
}) {
  const { target, expires } = assignment;
  const { added, removed, current } = membership(
    memberships,
    target.group,
    assignment,
  );
  const pending = !!(
    added.length ||
    removed.length ||
    assignment.copyUpdates?.length ||
    assignment.changed?.length
  );
  return (
    <button className={cn(option, className)} onClick={() => open(target)}>
      {pending ? (
        <RefreshCw className="text-purple" />
      ) : (
        <CheckCircle2 className="text-green" />
      )}
      <div>
        <span className="inline-flex min-w-0 items-center gap-1.75">
          <HarnessLogo name={target.harness} />
          <span>
            <b>{target.group}</b> for {target.harness}
          </span>
        </span>
        <small className="mt-1 block">
          {current.size} {current.size === 1 ? "resource" : "resources"}
          {expires
            ? " · expires " + new Date(expires * 1000).toLocaleString()
            : ""}
        </small>
        {pending && (
          <small className="mt-1 block text-purple">
            {added.length} to add, {removed.length} to remove
            {!!assignment.copyUpdates?.length &&
              ", " + assignment.copyUpdates.length + " to update"}
            {!!assignment.changed?.length &&
              ", " + assignment.changed.length + " edited or deleted"}
          </small>
        )}
      </div>
      <ChevronRight className="ml-auto text-muted" />
    </button>
  );
}

// The Harness and Scope pickers sit side by side.
const destination = cn(field, "m-0 min-w-0");
// Buttons at the end of the form.
const actions = "mt-4 flex flex-wrap items-center justify-start gap-2.5";

type Props = {
  station: Station;
  initial: Target;
  busy: boolean;
  setBusy: (busy: boolean) => void;
  apply: (payload: object, done: string) => void;
};
type Kind = "deploy" | "update" | "remove";
export function Activation({ station, initial, busy, setBusy, apply }: Props) {
  const { machine, data: snapshot } = station;
  const { catalog, memberships, assignments, inventory, home } = snapshot;
  const { visible: harnesses } = useHarnesses(snapshot.harnesses);
  const [target, setTarget] = useState(initial);
  const [overrides, setOverrides] = useState<string[]>();
  const [minutes, setMinutes] = useState(0);
  const [adopt, setAdopt] = useState(false);
  const [review, setReview] = useState<Review & { kind: Kind }>();
  const { choose, checking } = useAnswers((next) =>
    setReview((prev) => prev && { ...prev, ...next }),
  );
  const [problem, setProblem] = useState("");
  const [search, setSearch] = useState("");
  const { harness, project, group } = target;
  const select = (next: Target) => {
    setTarget(next);
    setReview(undefined);
    setOverrides(undefined);
    setAdopt(false);
    setProblem("");
    setMinutes(0);
    setSearch("");
  };
  const info = harnesses.find((h) => h.name === harness);
  if (!info) {
    // Settings can change while a review is open behind it.
    select({ ...target, harness: harnesses[0].name });
    return null;
  }
  const active = assignments.find(
    (a) =>
      a.target.group === group &&
      a.target.harness === harness &&
      a.target.project === project,
  );
  const { members, current, desired, added, removed, excluded } = membership(
    memberships,
    group,
    active,
    overrides,
  );
  const resources = new Map(inventory.items.map((r) => [r.id, r]));
  const places = destinations(snapshot, target);
  const canAdopt = adoptable(snapshot, target, excluded);
  const preview = async (disable: boolean) => {
    const common = {
      target,
      adopt: !disable && canAdopt && adopt,
      exclude: excluded,
    };
    setBusy(true);
    setProblem("");
    try {
      const next = await startReview(
        station,
        active && !disable
          ? { action: "refresh", ...common }
          : {
              action: "switch",
              ...common,
              enable: !disable,
              minutes: disable ? null : minutes || null,
            },
      );
      setReview({
        ...next,
        kind: disable ? "remove" : active ? "update" : "deploy",
      });
    } catch (e) {
      setProblem(String(e));
    } finally {
      setBusy(false);
    }
  };
  const verbs: Record<Kind, [string, string]> = {
    deploy: ["Deploy to " + harness, "Deployed " + group + " to "],
    update: ["Update " + harness, "Updated " + group + " in "],
    remove: ["Remove from " + harness, "Removed " + group + " from "],
  };
  const receipt = (kind: Kind) =>
    verbs[kind][1] +
    harness +
    (machine.alias ? " on " + machine.alias : "") +
    ".";
  const name = (id: string) => resources.get(id)?.name ?? id;
  const filtered = members
    .filter((id) =>
      [name(id), resources.get(id)?.kind, id]
        .join(" ")
        .toLowerCase()
        .includes(search.toLowerCase()),
    )
    .sort((a, b) => name(a).localeCompare(name(b)));
  const updates = active?.copyUpdates?.filter((id) => desired.has(id)) ?? [];
  const edited = active?.changed ?? [];
  const pending = !!(
    added.length ||
    removed.length ||
    updates.length ||
    edited.length
  );
  const changedExclusions =
    active &&
    overrides &&
    (active.excluded == null ||
      active.excluded.length !== overrides.length ||
      overrides.some((id) => !active.excluded?.includes(id)));
  return (
    <fieldset
      className="m-0 max-w-[760px] min-w-0 border-0 p-0 wrap-anywhere"
      disabled={busy}
    >
      <h2>{group}</h2>
      <p className="mt-1 mb-3.5">
        {label(machine)}
        {active
          ? " · " +
            current.size +
            (current.size === 1 ? " resource" : " resources") +
            " deployed"
          : ""}
        {active?.expires
          ? " · expires " + new Date(active.expires * 1000).toLocaleString()
          : ""}
      </p>
      {problem && (
        <p role="alert" className={alert}>
          {problem}
        </p>
      )}
      {review ? (
        <>
          <p className="mt-0 mb-2.5 inline-flex min-w-0 items-center gap-1.75 text-ink">
            <HarnessLogo name={harness} />
            <span>
              <b>{harness}</b> · {project ? short(project, home) : "Home"}
            </span>
          </p>
          {review.kind !== "remove" && runsCode(review) && (
            <p className="mt-0">
              Hooks and MCP servers can run code, so read their sources before
              you apply.
            </p>
          )}
          <ReviewedPlan
            review={review}
            choose={(decisions) => choose(review, decisions)}
          />
          <div className={actions}>
            <button
              className={cn(outline, "shrink-0")}
              onClick={() => setReview(undefined)}
            >
              Back
            </button>
            <button
              className={cn(primary, "shrink-0")}
              disabled={!ready(review) || checking}
              onClick={() =>
                apply(
                  { ...review.payload, review: review.plan.review },
                  receipt(review.kind),
                )
              }
            >
              {verbs[review.kind][0]}
            </button>
            {(checking || undecided(review) > 0) && (
              <span role="status" className="text-sm text-muted">
                {checking
                  ? "Checking your choices…"
                  : undecided(review) === 1
                    ? "1 choice left to make"
                    : undecided(review) + " choices left to make"}
              </span>
            )}
          </div>
        </>
      ) : (
        <>
          <div className="grid grid-cols-2 gap-3">
            <label className={destination}>
              Harness
              <SelectField
                label="Harness"
                className="mt-1.5"
                value={harness}
                onChange={(next) => select({ ...target, harness: next })}
                options={harnesses.map(({ name }) => ({
                  value: name,
                  label: name,
                  icon: <HarnessLogo name={name} />,
                }))}
              />
            </label>
            <label className={destination}>
              Scope
              <SelectField
                label="Scope"
                className="mt-1.5"
                value={project || ""}
                onChange={(next) =>
                  select({ ...target, project: next || null })
                }
                options={[
                  { value: "", label: "Home · all projects" },
                  ...catalog.projects.map((value) => ({
                    value,
                    label: short(value, home),
                  })),
                ]}
              />
            </label>
          </div>
          <dl className="my-3.5 grid grid-cols-[auto_minmax(0,1fr)] gap-x-3.5 gap-y-1.5 rounded-lg bg-bg px-3 py-2.5 text-xs [&_dd]:m-0 [&_dd]:font-mono [&_dd]:wrap-anywhere [&_dt]:font-[550] [&_dt]:text-muted">
            <dt>New files</dt>
            <dd>{catalog.copy_deployments ? "Copy" : "Symlink"}</dd>
            {!!active?.copies?.length && (
              <>
                <dt>Installed copies</dt>
                <dd>{active.copies.map(name).join(", ")}</dd>
              </>
            )}
            <dt>Skills</dt>
            <dd>{places && short(places.skills, home)}</dd>
            <dt>MCP</dt>
            <dd>{places?.mcp ? short(places.mcp, home) : "Read only"}</dd>
          </dl>
          {!active && (
            <label>
              Duration
              <SelectField
                label="Duration"
                className="mt-1.5"
                value={String(minutes)}
                onChange={(next) => {
                  setMinutes(Number(next));
                  setAdopt(false);
                }}
                options={[
                  { value: "0", label: "Until you remove it" },
                  { value: "15", label: "15 minutes" },
                  { value: "60", label: "1 hour" },
                  { value: "240", label: "4 hours" },
                  { value: "1440", label: "1 day" },
                ]}
              />
            </label>
          )}
          {minutes > 0 && (
            <p>
              RigRune removes it after this time while the app is open on this
              machine, or when you run <code>rigrune expire</code>.
            </p>
          )}
          {active && (
            <p className={cn(change, "my-2.5")}>
              {pending
                ? added.length + " to add, " + removed.length + " to remove"
                : changedExclusions
                  ? "Only which resources are left out will change."
                  : "Everything here is up to date. Change the selection below to leave resources out."}
              {updates.length > 0 && (
                <small className="mt-1 block">
                  Copies to update: {updates.map(name).join(", ")}
                </small>
              )}
              {edited.length > 0 && (
                <small className="mt-1 block">
                  Edited or deleted since:{" "}
                  {edited.map((path) => short(path, home)).join(", ")}
                </small>
              )}
              {removed.length > 0 && (
                <small className="mt-1 block">
                  Removing: {removed.map(name).join(", ")}
                </small>
              )}
            </p>
          )}
          {active && active.excluded == null && (
            <p>
              This deployment was made by an earlier version, which didn't
              record what was left out. Select anything you want to add.
            </p>
          )}
          <details
            className={cn(
              memberList,
              "max-h-[40vh] open:max-h-[min(260px,28vh)]",
            )}
            key={JSON.stringify(target)}
            open={!!active}
          >
            <summary className={memberSummary}>
              Include {desired.size} of {members.length} resources
            </summary>
            {members.length > 5 && (
              <input
                className="mt-2.5 mr-1.75 align-middle"
                aria-label="Filter members"
                placeholder="Filter members"
                value={search}
                onChange={(e) => setSearch(e.target.value)}
              />
            )}
            {filtered.map((id) => {
              const r = resources.get(id);
              return (
                <label key={id} className={member} title={id}>
                  <input
                    type="checkbox"
                    checked={desired.has(id)}
                    onChange={() => {
                      setOverrides(toggle(excluded, id));
                      setAdopt(false);
                    }}
                  />
                  <MemberIcon item={r} catalog={catalog} />
                  <span>{name(id)}</span>
                  <small>
                    {[
                      r ? (r.kind === "MCP" ? "MCP server" : r.kind) : null,
                      r?.scope ?? "Missing source",
                      active && !current.has(id) && desired.has(id)
                        ? "New"
                        : null,
                    ]
                      .filter(Boolean)
                      .join(" · ")}
                  </small>
                </label>
              );
            })}
          </details>
          {canAdopt && (
            <label className={adoptLabel}>
              <input
                type="checkbox"
                disabled={!!minutes || !!active?.expires}
                checked={adopt}
                onChange={() => setAdopt(!adopt)}
              />
              Also manage what is already here. Skill folders move into the
              library with a link in their place, and MCP servers can be paused
              with the collection.
            </label>
          )}
          <div className={actions}>
            {active && (
              <button
                className={cn(outline, "shrink-0")}
                onClick={() => preview(true)}
              >
                Review removal
              </button>
            )}
            {(!active || pending || changedExclusions) && (
              <button
                className={cn(primary, "shrink-0")}
                disabled={!desired.size}
                onClick={() => preview(false)}
              >
                Review {active ? "update" : "deployment"}
              </button>
            )}
          </div>
        </>
      )}
    </fieldset>
  );
}
