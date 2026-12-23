export type Page = "library" | "discover" | "deploy" | "usage" | "mcp";
export type Modal =
  | "deploy"
  | "share"
  | "tags"
  | "filter"
  | "collectionIcon"
  | "rename"
  | "history"
  | "new"
  | "create"
  | "composition"
  | "organize"
  | "suggest"
  | "issues"
  | "remove";
export const short = (path: string, home: string) =>
  path === home || path.startsWith(home + "/")
    ? "~" + path.slice(home.length)
    : path;

export const all = "All resources";
export type Open = (v: Modal | "settings" | "add") => void;
export type Navigate = (v: string) => void;
