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
  folder_colors?: Record<string, string>;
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
    | "Hooks"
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
  copyUpdates?: string[];
  excluded?: string[] | null;
  expires: number | null;
  target: Target;
  claims: Record<string, string[]>;
};
export type Snapshot = {
  now: number;
  identity?: string;
  imports: { path: string; origin?: string; paths: string[]; group: string }[];
  history: {
    pending: boolean;
    events: { title: string; status: string; time: number }[];
    restore: { title: string; id: string; paths: string[] } | null;
  };
  version: number;
  catalog: Catalog;
  memberships: Record<string, Record<string, string[]>>;
  inventory: {
    items: Resource[];
    warnings: string[];
    declared_names?: Record<string, string>;
  };
  assignments: Assignment[];
  rootChoices: string[];
  rootReaders?: Record<string, string[]>;
  harnesses: {
    name: string;
    user: string;
    project: string;
    mcp_user: string | null;
    mcp_project: string | null;
    support?: "supported" | "experimental";
  }[];
  home: string;
};
export type Plan = { changes: string[]; blocked: string[]; review: string };
export function getLabels(catalog: Catalog, id: string): Labels {
  return catalog.labels[id] ?? { groups: [], tags: [], favorite: false };
}
export function belongs(groups: string[], group: string) {
  return groups.some((g) => g === group || g.startsWith(group + "/"));
}
export function toggle(list: string[], v: string) {
  return list.includes(v) ? list.filter((i) => i !== v) : [...list, v];
}
