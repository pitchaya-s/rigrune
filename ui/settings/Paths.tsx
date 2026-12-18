import { useState } from "react";
import { Folder, Plus, X } from "lucide-react";
import { short } from "../app/navigation";
import { cn, danger, line, placeholder, primary } from "../components/ui";
import type { Catalog, Snapshot } from "../lib/types";

export type CatalogSettings = {
  snapshot: Snapshot;
  save: (edit: (catalog: Catalog) => void, after?: () => void) => void;
  busy: boolean;
};

export function expandPath(value: string, home: string) {
  return value
    .trim()
    .replace(/^~\//, () => home + "/")
    .replace(/\/+$/, "");
}

export function Paths({
  kind,
  snapshot,
  save,
  busy,
}: CatalogSettings & { kind: "projects" | "sources" }) {
  const [value, setValue] = useState("");
  const projects = kind === "projects";
  const { home, catalog, assignments } = snapshot;
  const paths = catalog[kind];
  const path = expandPath(value, home);
  const duplicate = paths.includes(path);
  return (
    <>
      <p>
        {projects
          ? "Scan a project’s native configuration and make it available as a deployment target."
          : "Index a skill directory, a folder of skills, or a folder containing .mcp.json. RigRune also scans default harness locations."}
      </p>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          if (!path || duplicate || busy) return;
          save(
            (d) => d[kind].push(path),
            () => setValue(""),
          );
        }}
      >
        <label htmlFor="settings-path">
          {projects ? "Project path" : "Folder path"}
        </label>
        <div className={line}>
          <input
            id="settings-path"
            className="flex-1"
            required
            disabled={busy}
            spellCheck={false}
            placeholder={projects ? "~/projects/example" : "~/skills"}
            value={value}
            onChange={(e) => setValue(e.target.value)}
          />
          <button className={primary} disabled={busy || !path || duplicate}>
            <Plus />
            {projects ? "Add project" : "Add folder"}
          </button>
        </div>
        {duplicate && <p role="status">This path is already listed.</p>}
      </form>
      <h3>
        {projects ? "Projects" : "Resource folders"}
        <em>{paths.length}</em>
      </h3>
      {!paths.length ? (
        <p className={placeholder}>
          {projects ? "No projects added yet." : "No extra folders added yet."}
        </p>
      ) : (
        <>
          {paths.map((p) => {
            const active =
              projects && assignments.some((a) => a.target.project === p);
            return (
              <div key={p} className={cn(line, "border-b border-line py-2")}>
                <Folder className="text-purple" />
                <div className="min-w-0 flex-1">
                  <code className="bg-transparent p-0 text-ink" title={p}>
                    {short(p, home)}
                  </code>
                  {active && (
                    <small>
                      Disable active assignments before removing this project.
                    </small>
                  )}
                </div>
                <button
                  className={danger}
                  title="Stop indexing"
                  aria-label={"Stop indexing " + short(p, home)}
                  disabled={busy || active}
                  onClick={() =>
                    save((d) => {
                      d[kind] = d[kind].filter((v) => v !== p);
                    })
                  }
                >
                  <X />
                </button>
              </div>
            );
          })}
          <p>Removing a path stops indexing it. Files stay in place.</p>
        </>
      )}
    </>
  );
}
