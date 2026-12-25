export type Page =
  "library" | "discover" | "deploy" | "usage" | "mcp" | "memory" | "sessions";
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
