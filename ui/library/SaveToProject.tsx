import { Check, RefreshCw } from "lucide-react";
import { useEffect, useState } from "react";
import { short } from "../app/navigation";
import type { LibraryWorkspace } from "../app/useLibraryWorkspace";
import { DialogActions } from "../components/Dialog";
import { FileDifferences } from "../components/FileDifferences";
import { SelectField } from "../components/FilterMenu";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import { alert, cn, member, members, primary } from "../components/ui";
import { LeftOut, listed, type Left } from "../discover/ProjectReview";
import { call } from "../lib/hosts";
import { toggle, type Difference } from "../lib/types";
import { useHarnesses } from "../settings/preferences";

type Found = {
  folder: string;
  /** There is no file yet. */
  new: boolean;
  left: Left[];
  dropped: string[];
  changes: string[];
  files: Difference[];
  review: string;
};

/** Writes a collection into a project, for other people to install. */
export function SaveToProject({ model }: { model: LibraryWorkspace }) {
  const {
    source: snapshot,
    group,
    library: { machine, busy, load },
    dialogs: { close },
    actions: { showSettings },
  } = model;
  const { visible } = useHarnesses(snapshot.harnesses);
  const { catalog, home, projectFiles = [], suggestedProjects = [] } = snapshot;
  const placed = snapshot.assignments.filter((a) => a.target.group === group);
  const projects = [
    ...new Set([
      ...projectFiles.filter((p) => p.group === group).map((p) => p.path),
      ...placed.flatMap((a) => a.target.project ?? []),
      ...catalog.projects,
      ...suggestedProjects,
    ]),
  ].filter((path) => !snapshot.missingProjects?.includes(path));
  const [folder, setFolder] = useState(() =>
    projectFiles.some((p) => p.group === group) ||
    placed.some((a) => a.target.project) ||
    projects.length === 1
      ? projects[0]
      : "",
  );
  const [picked, setPicked] = useState<string[]>();
  const [found, setFound] = useState<Found>();
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(false);
  const [saved, setSaved] = useState(false);
  const harnesses =
    picked ??
    placed
      .filter((a) => a.target.project === folder)
      .map((a) => a.target.harness);
  // A file that is there already keeps the ones it names.
  const fresh = !projectFiles.some((p) => p.path === folder);
  const request = {
    action: "project",
    operation: "save",
    folder,
    group,
    harnesses: fresh ? harnesses : [],
  };
  const query = JSON.stringify(request);
  const { version } = snapshot;
  useEffect(() => {
    if (!folder || saved) return;
    let current = true;
    setLoading(true);
    setError("");
    call<Found>(machine, JSON.parse(query))
      .then((data) => current && setFound(data))
      .catch((e) => {
        if (!current) return;
        setFound(undefined);
        setError(String(e).replace(/^(Error: )+/, ""));
      })
      .finally(() => current && setLoading(false));
    return () => {
      current = false;
    };
  }, [machine, folder, query, version, saved]);

  if (saved && found)
    return (
      <>
        <p className="flex items-center gap-2 text-ink">
          <Check className="size-4 shrink-0 text-green" />
          Saved to {short(found.folder, home)}.
        </p>
        <p>
          Commit {listed(roots(found.files))} to share it. Others install it
          with <code>rigrune project install</code> or <code>apm install</code>.
        </p>
        <DialogActions cancel={close} label="Done" />
      </>
    );
  const out = found?.left.filter((one) => !one.kept) ?? [];
  const notes = found?.left.filter((one) => one.kept) ?? [];
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        if (found && !loading)
          void load({ ...request, review: found.review }, () => setSaved(true));
      }}
    >
      <p>
        This lists the collection in the project's <code>apm.yml</code>, so
        others who work on it can install the same.
      </p>
      {projects.length ? (
        <label>
          Project
          <SelectField
            label="Project"
            className="mt-1.5"
            disabled={busy}
            value={folder}
            onChange={(next) => {
              setFound(undefined);
              setPicked(undefined);
              setFolder(next);
            }}
            options={[
              ...(folder ? [] : [{ value: "", label: "Choose a project" }]),
              ...projects.map((path) => ({
                value: path,
                label: short(path, home),
              })),
            ]}
          />
        </label>
      ) : (
        <p>
          No projects added yet.{" "}
          <button
            type="button"
            className="px-1 text-purple"
            onClick={() => {
              close();
              showSettings("projects");
            }}
          >
            Add a project
          </button>
        </p>
      )}
      {folder && fresh && (
        <>
          <h3 className="mt-4 mb-1.5 text-sm font-medium text-ink">
            Harnesses
          </h3>
          <div
            className={cn(
              members,
              "grid max-h-none grid-cols-3 rounded-lg border border-line p-1",
            )}
          >
            {visible.map(({ name }) => (
              <label key={name} className={cn(member, "py-1")}>
                <input
                  type="checkbox"
                  disabled={busy}
                  checked={harnesses.includes(name)}
                  onChange={() => setPicked(toggle(harnesses, name))}
                />
                <HarnessLogo name={name} className="size-4" />
                <span className="truncate">{name}</span>
              </label>
            ))}
          </div>
          <p className="mt-1.5 mb-0 text-xs text-muted">
            Choose none to leave it to whoever installs it.
          </p>
        </>
      )}
      {error && (
        <p role="alert" className={cn(alert, "mt-4 mb-0 text-sm")}>
          {error}
        </p>
      )}
      {folder && !found && !error && (
        <p role="status" className="mt-4 flex items-center gap-2 text-muted">
          <RefreshCw className="size-3.75 animate-spin" />
          Comparing with the project…
        </p>
      )}
      {found && (
        <div className={cn(loading && "opacity-60")}>
          <LeftOut title="Left out" rows={out} />
          <LeftOut title="Good to know" rows={notes} />
          {found.dropped.length > 0 && (
            <p>
              {listed(found.dropped)}{" "}
              {found.dropped.length === 1 ? "leaves" : "leave"} the file or{" "}
              {found.dropped.length === 1 ? "gets" : "get"} a newer version.
            </p>
          )}
          {found.files.length > 0 ? (
            <section className="mt-5" aria-label="What changes">
              <h3 className="mt-0">
                What changes<em>{found.files.length}</em>
              </h3>
              <FileDifferences files={found.files} className="max-h-[42vh]" />
            </section>
          ) : (
            <p className="mb-0">
              The project already has everything in {group}.
            </p>
          )}
        </div>
      )}
      <DialogActions cancel={close} busy={busy}>
        <button
          className={primary}
          disabled={busy || loading || !found?.files.length}
        >
          Save
        </button>
      </DialogActions>
    </form>
  );
}

/** The files and folders to commit, such as `apm.yml` and `.apm`. */
const roots = (files: Difference[]) => [
  ...new Set(files.map(({ path }) => path.split("/")[0])),
];
