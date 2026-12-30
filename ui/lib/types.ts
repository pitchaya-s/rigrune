export type Labels = {
  icon?: string;
  icon_color?: string;
  favorite: boolean;
  groups: string[];
  tags: string[];
};
export type Recipe = { includes: string[]; filters: string[]; omit: string[] };
export type Catalog = {
  copy_deployments?: boolean;
  copy_into_projects?: boolean;
  /** Hidden unless copies go into projects, when nobody chose. */
  hide_from_git?: boolean | null;
  folder_icons?: Record<string, string>;
  folder_colors?: Record<string, string>;
  pinned?: string[];
  /** For the custom order. Collections missing here come last. */
  order?: string[];
  roots: Record<string, string>;
  recipes: Record<string, Recipe>;
  filters: Record<string, import("../library/organization").Filter>;
  groups: string[];
  labels: Record<string, Labels>;
  origins: Record<string, string>;
  sources: string[];
  projects: string[];
};
export type Resource = {
  id: string;
  name: string;
  description: string;
  kind:
    | "Skill"
    | "MCP"
    | "Agent"
    | "Instructions"
    | "Command"
    | "Rule"
    | "Settings"
    | "Hook"
    | "Plugins";
  scope: string;
  locations?: Record<string, string[]>;
  path: string;
  links?: string[];
  readers: string[];
};
export type Target = { group: string; project: string | null; harness: string };
export type Assignment = {
  copies?: string[];
  updates?: string[];
  /** Deployed files that were edited or deleted since. */
  changed?: string[];
  // Skills this harness reads from another harness's folder, by ID.
  provided?: Record<string, string>;
  // Skills left in a folder the harness no longer reads. An update moves them.
  moved?: string[];
  excluded?: string[] | null;
  expires: number | null;
  target: Target;
  claims: Record<string, string[]>;
};
/** A named set of deployments in Home. */
export type Profile = {
  name: string;
  current: boolean;
  /** Used last, but something was deployed or removed since. */
  changed: boolean;
  deployments: { group: string; harness: string; exclude?: string[] }[];
  /** What switching to it changes. */
  rows: import("../deploy/stations").Choice[];
};
export type Snapshot = {
  now: number;
  /** Missing on machines with an older RigRune. */
  profiles?: Profile[];
  /** The skill that teaches agents to use RigRune. */
  guide?: {
    status: "missing" | "current" | "outdated";
    /** The collection that has it. */
    group: string | null;
    /** Harnesses that are set up here. */
    ready: string[];
  };
  identity?: string;
  /** Folders other agent apps have opened that aren't registered here. */
  suggestedProjects?: string[];
  /** Projects with an `apm.yml`, and the collection each was set up in. */
  projectFiles?: { path: string; group: string | null }[];
  /** Projects whose folder was moved or deleted. */
  missingProjects?: string[];
  /** One value per distinct content, for resources that share a name. */
  variants?: Record<string, string>;
  /** Groups of resources with the same contents, whatever their names. */
  copies?: string[][];
  imports: { path: string; origin?: string; paths: string[]; group: string }[];
  history: {
    pending: boolean;
    events: { id: string; title: string; status: string; time: number }[];
    restore: { title: string; id: string; paths: string[] } | null;
  };
  version: number;
  catalog: Catalog;
  memberships: Record<string, Record<string, string[]>>;
  inventory: {
    items: Resource[];
    warnings: string[];
    declared_names?: Record<string, string>;
    /** Settings files that are links, with the file each leads to. */
    linked?: Record<string, string>;
    /** Entries of shared MCP servers, with the ID of the server each uses. */
    shared?: Record<string, string>;
    /** The full path an MCP server starts from, where that isn't there. */
    missing?: Record<string, string>;
  };
  assignments: Assignment[];
  rootChoices: string[];
  rootReaders?: Record<string, string[]>;
  // The harnesses whose skill folders each harness also reads.
  skillSources?: Record<string, { home: string[]; project: string[] }>;
  // Settings that restrict imports from other harnesses.
  compat?: IsolationSwitch[];
  harnesses: {
    name: string;
    user: string;
    project: string;
    mcp_user: string | null;
    mcp_project: string | null;
    /** It skips links that lead out of a project, so it gets copies there. */
    project_copies?: boolean;
  }[];
  home: string;
};
export type IsolationSwitch = {
  harness: string;
  /** On unless turned off. Every switch starts on. */
  on: boolean;
  /** On, but its settings apply with the next deployment. */
  waiting?: boolean;
  applied?: boolean;
  file: string;
  // Folders the harness stops reading. Empty when it hides skills by name.
  folders: string[];
  denied?: string[];
};
export type Difference = {
  path: string;
  before?: string;
  after?: string;
  /** Why there is no text to compare. */
  note?: string;
};
export type Decision = "keep" | "replace";
/** Something different is already where a resource would go. */
export type Conflict = {
  target: Target;
  key: string;
  id: string;
  name: string;
  kind: Resource["kind"];
  path: string;
  existing: string | null;
  /** Two members of the collection would go to the same place. */
  both: boolean;
  locked: string | null;
  message: string;
  files: Difference[];
};
export type Plan = {
  changes: string[];
  blocked: string[];
  review: string;
  conflicts?: Conflict[];
  /** MCP servers it adds, with the project each one is for. */
  servers?: { id: string; name: string; project: string | null }[];
};
export function getLabels(catalog: Catalog, id: string): Labels {
  return catalog.labels[id] ?? { groups: [], tags: [], favorite: false };
}
export function belongs(groups: string[], group: string) {
  return groups.some((g) => g === group || g.startsWith(group + "/"));
}
export function toggle(list: string[], v: string) {
  return list.includes(v) ? list.filter((i) => i !== v) : [...list, v];
}

// Skills an assignment has: its own copies plus those it reads from another
// harness's folder. A copy of a skill read elsewhere is a duplicate.
export function assignmentSkills(active?: Assignment) {
  const claimed = new Set(Object.values(active?.claims ?? {}).flat());
  const provided = Object.keys(active?.provided ?? {});
  return {
    current: new Set([...claimed, ...provided]),
    duplicates: provided.filter((id) => claimed.has(id)),
  };
}
