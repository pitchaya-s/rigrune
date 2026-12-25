import { short } from "../app/navigation";
import type { Resource, Snapshot } from "../lib/types";

type Import = Snapshot["imports"][number];
const folders = new WeakMap<Import[], Map<string, Import>>();

/** The import that a file belongs to. A library can have thousands of them. */
function importOf(path: string, imports: Import[]) {
  let known = folders.get(imports);
  if (!known)
    folders.set(imports, (known = new Map(imports.map((i) => [i.path, i]))));
  for (let end = path.lastIndexOf("/"); end > 0;) {
    const found = known.get(path.slice(0, end));
    if (found) return found;
    end = path.lastIndexOf("/", end - 1);
  }
}

/**
 * Where a resource is kept, shown under its name. A skill is a folder, so this
 * names its parent. Imports live in folders named by a digest, so they show
 * where they came from instead.
 */
export function place(
  { kind, path }: Pick<Resource, "kind" | "path">,
  { imports, home }: Snapshot,
) {
  const source = importOf(path, imports);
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
