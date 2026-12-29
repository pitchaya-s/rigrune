export type Page =
  | "library"
  | "discover"
  | "deploy"
  | "usage"
  | "mcp"
  | "sync"
  | "memory"
  | "sessions";
/** The areas in the strip at the left edge. A page belongs to one of them. */
export const areas = {
  library: ["library", "mcp", "sync"],
  discover: ["discover"],
  deploy: ["deploy"],
  sessions: ["sessions", "memory"],
  usage: ["usage"],
} satisfies Record<string, Page[]>;
export type Area = keyof typeof areas;
export const areaOf = (page: Page) =>
  (Object.keys(areas) as Area[]).find((area) =>
    (areas[area] as Page[]).includes(page),
  )!;
export type Modal =
  | "deploy"
  | "share"
  | "tags"
  | "filter"
  | "collectionIcon"
  | "rename"
  | "history"
  | "new"
  | "folder"
  | "move"
  | "create"
  | "composition"
  | "organize"
  | "suggest"
  | "issues"
  | "test"
  | "project"
  | "remove";
/** A path as people write it. Library folders named by digest are cut short. */
export const short = (path: string, home: string) =>
  (path === home || path.startsWith(home + "/")
    ? "~" + path.slice(home.length)
    : path
  ).replace(/(\/(?:bundles|skills)\/[0-9a-f]{8})[0-9a-f]{56}/g, "$1…");

export const all = "All resources";
export type Open = (v: Modal | "settings" | "add") => void;
export type Navigate = (v: string) => void;
