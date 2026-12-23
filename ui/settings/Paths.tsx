import { useState } from "react";
import { Folder, Plus, X } from "lucide-react";
import { short } from "../app/navigation";
import {
  cn,
  danger,
  line,
  outline,
  placeholder,
  primary,
} from "../components/ui";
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
  const found = projects
    ? (snapshot.suggestedProjects ?? []).filter((p) => !paths.includes(p))
    : [];
  return (
    <>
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
            const gone = projects && snapshot.missingProjects?.includes(p);
            return (
              <div key={p} className={cn(line, "border-b border-line py-2")}>
                <Folder className="text-purple" />
                <div className="min-w-0 flex-1">
                  <code title={p}>{short(p, home)}</code>
                  {(gone || active) && (
                    <small>
                      {gone && "This folder is no longer there. "}
                      {active &&
                        "Remove its deployments before removing this project."}
                    </small>
                  )}
                </div>
                <button
                  className={danger}
                  title="Remove from the list"
                  aria-label={"Remove " + short(p, home)}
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
          <p>Removing a folder from this list leaves its files alone.</p>
        </>
      )}
      {found.length > 0 && (
        <>
          <h3>
            Found on this machine<em>{found.length}</em>
          </h3>
          <p>Folders where you have used Claude Code or Codex.</p>
          {found.map((p) => (
            <div key={p} className={cn(line, "border-b border-line py-2")}>
              <Folder className="text-muted" />
              <code className="min-w-0 flex-1" title={p}>
                {short(p, home)}
              </code>
              <button
                className={cn(outline, "min-h-8")}
                aria-label={"Add " + short(p, home)}
                disabled={busy}
                onClick={() => save((d) => d.projects.push(p))}
              >
                Add
              </button>
            </div>
          ))}
        </>
      )}
    </>
  );
}
