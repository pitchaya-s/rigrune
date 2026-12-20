import { SelectField } from "../components/FilterMenu";
import { MemberIcon } from "../components/resources/ResourceIcon";
import { useHarnesses } from "../settings/preferences";
import { useState } from "react";
import { CheckCircle2, ChevronRight, RefreshCw } from "lucide-react";
import { call, type Machine } from "../lib/hosts";
import {
  assignmentSkills,
  toggle,
  type Assignment,
  type Plan,
  type Snapshot,
  type Target,
} from "../lib/types";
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
    assignment.copyUpdates?.length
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
          {target.project || "Home"}, {current.size} active
          {expires
            ? ", expires " + new Date(expires * 1000).toLocaleString()
            : ""}
        </small>
        {pending && (
          <small className="mt-1 block text-purple">
            {added.length} to add, {removed.length} to remove
            {!!assignment.copyUpdates?.length &&
              ", " + assignment.copyUpdates.length + " to update"}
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
  snapshot: Snapshot;
  machine: Machine;
  initial: Target;
  busy: boolean;
  setBusy: (busy: boolean) => void;
  apply: (payload: object) => void;
};
type Review = { payload: object; plan: Plan; button: string; disable: boolean };
export function Activation({
  snapshot,
  machine,
  initial,
  busy,
  setBusy,
  apply,
}: Props) {
  const { catalog, memberships, home, assignments, inventory } = snapshot;
  const { visible: harnesses } = useHarnesses(snapshot.harnesses);
  const [target, setTarget] = useState(initial);
  const [overrides, setOverrides] = useState<string[]>();
  const [minutes, setMinutes] = useState(0);
  const [adopt, setAdopt] = useState(false);
  const [review, setReview] = useState<Review>();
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
  function resolve(path: string) {
    if (!project) {
      for (const [dir, root] of Object.entries(catalog.roots)) {
        if (path.startsWith(dir + "/")) return root + path.slice(dir.length);
      }
    }
    return (project || home) + "/" + path;
  }
  const skillDir = resolve(project ? info.project : info.user);
  const mcp = project ? info.mcp_project : info.mcp_user;
  const mcpFile = mcp && resolve(mcp);
  const canAdopt = members.some((id) => {
    const r = resources.get(id);
    if (!r || current.has(id) || !desired.has(id)) return false;
    if (r.kind === "MCP")
      return (
        !!mcpFile &&
        r.scope !== "Paused" &&
        r.path.replace(/\.jsonc$/, ".json") ===
          mcpFile.replace(/\.jsonc$/, ".json")
      );
    return (
      r.kind === "Skill" &&
      [r.path, ...(r.links ?? [])].includes(skillDir + "/" + r.name)
    );
  });
  const preview = async (disable: boolean) => {
    const common = {
      target,
      adopt: !disable && canAdopt && adopt,
      exclude: excluded,
    };
    const payload =
      active && !disable
        ? { action: "refresh", ...common }
        : {
            action: "switch",
            ...common,
            enable: !disable,
            minutes: disable ? null : minutes || null,
          };
    setBusy(true);
    setProblem("");
    try {
      const plan = await call<Plan>(machine, payload);
      setReview({
        payload,
        plan,
        button: disable
          ? "Disable collection"
          : active
            ? "Apply update"
            : "Enable collection",
        disable,
      });
    } catch (e) {
      setProblem(String(e));
    } finally {
      setBusy(false);
    }
  };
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
  const pending = !!(added.length || removed.length || updates.length);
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
        {machine.alias || "This computer"}
        {active ? ", " + current.size + " active" : ""}
        {active?.expires
          ? ", expires " + new Date(active.expires * 1000).toLocaleString()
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
              <b>{harness}</b>, {project || "Home"}
            </span>
          </p>
          {review.plan.changes.map((text, i) => (
            <p key={i} className={cn(change, "my-2.5")}>
              {text}
            </p>
          ))}
          {review.plan.blocked.map((text, i) => (
            <p key={i} className={alert}>
              {text}
            </p>
          ))}
          {!review.disable && !review.plan.blocked.length && (
            <p className={alert}>
              Review the entire source before continuing. MCP commands can run
              code. Linked skills reflect future edits.
            </p>
          )}
          <div className={actions}>
            <button
              className={cn(outline, "shrink-0")}
              onClick={() => setReview(undefined)}
            >
              Back
            </button>
            {!review.plan.blocked.length && (
              <button
                className={cn(primary, "shrink-0")}
                onClick={() =>
                  apply({ ...review.payload, review: review.plan.review })
                }
              >
                {review.button}
              </button>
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
                  ...catalog.projects,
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
            <dd>{skillDir}</dd>
            <dt>MCP</dt>
            <dd>{mcpFile || "Read only"}</dd>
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
                  { value: "0", label: "Persistent" },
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
              Expiry runs while this machine is selected and connected with no
              dialog open, or when you run the CLI expire command.
            </p>
          )}
          {active && (
            <p className={cn(change, "my-2.5")}>
              {pending
                ? added.length + " to add, " + removed.length + " to remove"
                : changedExclusions
                  ? "Only the saved exclusions will change."
                  : "Current membership is applied. Change the selection below to customize this assignment."}
              {updates.length > 0 && (
                <small className="mt-1 block">
                  Update copies: {updates.map(name).join(", ")}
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
              Earlier versions only saved active resources. Select any other
              members to include them.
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
                      .join(", ")}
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
              Manage existing entries at this destination. RigRune can move
              skill folders into the library and link them back, manage existing
              skill links and pause selected MCP servers in their native file.
            </label>
          )}
          <div className={actions}>
            {active && (
              <button
                className={cn(outline, "shrink-0")}
                onClick={() => preview(true)}
              >
                Review deactivation
              </button>
            )}
            {(!active || pending || changedExclusions) && (
              <button
                className={cn(primary, "shrink-0")}
                disabled={!desired.size}
                onClick={() => preview(false)}
              >
                Review {active ? "update" : "activation"}
              </button>
            )}
          </div>
        </>
      )}
    </fieldset>
  );
}
