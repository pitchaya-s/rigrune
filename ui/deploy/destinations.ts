import { assignmentSkills, type Snapshot, type Target } from "../lib/types";

/** The skills folder and MCP file a harness reads at this target. */
export function destinations(snapshot: Snapshot, target: Target) {
  const { catalog, home, harnesses } = snapshot;
  const { project, harness } = target;
  const info = harnesses.find((h) => h.name === harness);
  if (!info) return;
  function resolve(path: string) {
    if (!project)
      for (const [dir, root] of Object.entries(catalog.roots))
        if (path.startsWith(dir + "/")) return root + path.slice(dir.length);
    return (project || home) + "/" + path;
  }
  const mcp = project ? info.mcp_project : info.mcp_user;
  return {
    skills: resolve(project ? info.project : info.user),
    copies:
      !!catalog.copy_deployments ||
      (!!project && (!!catalog.copy_into_projects || !!info.project_copies)),
    mcp: mcp && resolve(mcp),
  };
}

/** Whether RigRune could start managing resources that already live here. */
export function adoptable(
  snapshot: Snapshot,
  target: Target,
  excluded: string[],
) {
  const places = destinations(snapshot, target);
  if (!places) return false;
  const { inventory, assignments, memberships } = snapshot;
  const members = memberships[target.group] ?? {};
  const { current } = assignmentSkills(
    assignments.find(
      (a) =>
        a.target.group === target.group &&
        a.target.harness === target.harness &&
        a.target.project === target.project,
    ),
  );
  const plain = (path: string) => path.replace(/\.jsonc$/, ".json");
  return inventory.items.some((r) => {
    if (!members[r.id] || current.has(r.id) || excluded.includes(r.id))
      return false;
    if (r.kind === "MCP")
      return (
        !!places.mcp &&
        r.scope !== "Paused" &&
        plain(r.path) === plain(places.mcp)
      );
    return (
      r.kind === "Skill" &&
      [r.path, ...(r.links ?? [])].includes(places.skills + "/" + r.name)
    );
  });
}
