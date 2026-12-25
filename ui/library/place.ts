import { short } from "../app/navigation";
import type { Resource, Snapshot } from "../lib/types";

/**
 * Where a resource is kept, shown under its name. A skill is a folder, so this
 * names its parent. Imports live in folders named by a digest, so they show
 * where they came from instead.
 */
export function place(
  { kind, path }: Pick<Resource, "kind" | "path">,
  { imports, home }: Snapshot,
) {
  const source = imports.find((i) => path.startsWith(i.path + "/"));
  // Skills that RigRune moved out of a harness's folder.
  if (/\/skills\/[0-9a-f]{64}\//.test(path)) return "In your library";
  if (!source)
    return short(
      kind === "MCP" ? path : path.slice(0, path.lastIndexOf("/")),
      home,
    );
  // "owner/repository@commit" or "mcp.example.com / server name".
  const origin = source.origin?.split(/@| \/ /)[0];
  return origin ? "From " + origin : "In your library";
}
