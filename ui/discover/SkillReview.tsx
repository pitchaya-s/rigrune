import { SelectField } from "../components/FilterMenu";
import { useEffect, useState } from "react";
import {
  ArrowLeft,
  Download,
  FileText,
  RefreshCw,
  TriangleAlert,
} from "lucide-react";
import { FileDifferences } from "../components/FileDifferences";
import { call, type Machine } from "../lib/hosts";
import type { Difference } from "../lib/types";
import { alert, change, cn, goBack, line, primary } from "../components/ui";
import { ViewToggle } from "../components/ViewToggle";
import { usePreferences } from "../settings/preferences";
import { Cards, type CardActions } from "./MarketplaceCards";
import {
  entryKind,
  pathsNoun,
  repositoryEntries,
  similarSkills,
  type Entry,
  type DocumentKind,
  type Kinds,
} from "./catalog";

export type Selection = {
  entry: Entry;
  matches: Entry[];
  paths?: string[];
  /** The import this replaces, and what changes in it. */
  update?: { source: string; differences: Difference[] };
  /** Agents and commands among the selected repository paths. */
  kinds?: Kinds;
};
type Preview = {
  path: string;
  revision: string;
  paths: string[];
  files: string[];
  code?: string[];
  document: string | null;
  /** Set when the selection is a single agent, command or hook file. */
  kind?: DocumentKind;
  kinds?: Kinds;
};

export function SkillReview({
  machine,
  selection,
  back,
  actions,
  controls,
  save,
}: {
  machine: Machine;
  selection: Selection;
  back: () => void;
  actions: CardActions;
  controls: React.ReactNode;
  save: (entry: Entry) => void;
}) {
  const { entry, matches, paths, update } = selection;
  const {
    discoverView: [view, setView],
    relatedCount: [limit],
  } = usePreferences();
  const [expanded, setExpanded] = useState(false);
  const [path, setPath] = useState(entry.path);
  const [chosen, setFile] = useState("SKILL.md");
  const [result, setResult] = useState<Preview>();
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(true);
  const [attempt, retry] = useState(0);
  const repo = entry.repo!;
  const revision = entry.revision;
  useEffect(() => {
    let current = true;
    setLoading(true);
    setError("");
    call<Preview>(machine, {
      action: "browse",
      repo,
      revision,
      name: entry.name,
      paths: path ? [path] : [],
    })
      .then((data) => {
        if (!data.path || !Array.isArray(data.files))
          throw new Error(
            "Update RigRune on the source machine to review individual skills.",
          );
        if (current) setResult(data);
      })
      .catch((e) => {
        if (current) setError(String(e).replace(/^(Error: )+/, ""));
      })
      .finally(() => {
        if (current) setLoading(false);
      });
    return () => {
      current = false;
    };
  }, [machine, repo, revision, entry.name, path, attempt]);
  // An agent or command is one file. A hook opens on its JSON and lists the
  // scripts it runs. A skill opens on its SKILL.md.
  const main = result?.kind ? result.files[0] : "SKILL.md";
  const hook = result?.kind === "Hook";
  const file =
    result?.kind && !hook
      ? main
      : hook && !result.files.includes(chosen)
        ? main
        : chosen;
  const kind = result?.kind ?? entryKind(entry);
  const what = kind === "MCP" ? "skill" : kind.toLowerCase();
  const otherPaths = result?.paths.filter((p) => p !== result.path) ?? [];
  const siblings = result
    ? repositoryEntries(
        repo,
        result.revision,
        expanded ? otherPaths : otherPaths.slice(0, limit),
        result.kinds,
      )
    : [];
  const similar = similarSkills(entry, matches, limit);
  const selected =
    paths && paths.length > 1
      ? pathsNoun(paths, selection.kinds ?? result?.kinds)
      : "";
  return (
    <>
      <button className={goBack} onClick={back}>
        <ArrowLeft /> Back to results
      </button>
      <div className={cn(line, "flex-wrap")}>
        <div className="min-w-0 wrap-anywhere">
          <h2>
            {selected && paths
              ? `${paths.length} ${selected}`
              : (entry.title ?? entry.name)}
          </h2>
          <small>
            {repo}
            {result && (
              <>
                /{result.path} at <code>{result.revision.slice(0, 10)}</code>
              </>
            )}
          </small>
        </div>
        <div className="flex flex-wrap items-end gap-3">
          {controls}
          <button
            className={primary}
            disabled={!result || loading}
            onClick={() =>
              result &&
              save({ ...entry, revision: result.revision, path: result.path })
            }
          >
            <Download />
            {update ? "Update" : "Install"}
          </button>
        </div>
      </div>
      {update && (
        <section className="my-5" aria-label="What changes">
          <h3 className="mt-0">
            What changes<em>{update.differences.length}</em>
          </h3>
          <FileDifferences
            files={update.differences}
            className="max-h-[55vh]"
          />
        </section>
      )}
      {loading && (
        <p role="status" className={cn(change, "flex gap-2 items-center")}>
          <RefreshCw className="animate-spin" />
          Loading {what}…
        </p>
      )}
      {error && (
        <div role="alert" className={cn(alert, line)}>
          {error}
          <button onClick={() => retry(attempt + 1)}>Retry</button>
        </div>
      )}
      {selected && paths && (
        <label>
          {selected === "skills" ? "Skill folder" : "Selected item"}
          <SelectField
            label={selected === "skills" ? "Skill folder" : "Selected item"}
            className="mt-1.5"
            value={path ?? paths[0]}
            options={paths}
            onChange={(next) => {
              setPath(next);
              setFile("SKILL.md");
              setResult(undefined);
            }}
          />
        </label>
      )}
      {result && (
        <>
          {!!result.code?.length && (
            <div role="note" className={cn(alert, "mt-5 text-sm")}>
              <p className="m-0 flex items-center gap-2 font-medium">
                <TriangleAlert className="shrink-0" />
                {hook
                  ? "This hook runs commands on its own"
                  : result.kind
                    ? "This command runs shell commands when you use it"
                    : result.code.length === 1
                      ? "This skill includes a file an agent could run"
                      : `This skill includes ${result.code.length} files an agent could run`}
              </p>
              <p className="mt-1 mb-2">
                {hook
                  ? "Harnesses run its commands with your permissions on the events it lists, without asking. Read the file and its scripts before installing."
                  : result.kind
                    ? "Its !`…` lines run with your permissions before the agent reads the prompt. Read them before installing."
                    : "Agents may execute scripts from a skill with your permissions. Read them before installing."}
              </p>
              <div className="flex flex-wrap gap-1.5">
                {result.code.map((name) => (
                  <button
                    key={name}
                    className="rounded-md bg-surface px-2 py-0.5 font-mono text-xs text-ink aria-pressed:outline aria-pressed:outline-warn"
                    aria-pressed={file === name}
                    onClick={() => setFile(name)}
                  >
                    {name}
                  </button>
                ))}
              </div>
            </div>
          )}
          <div className="mt-5 overflow-hidden rounded-2xl border border-line">
            <div className="flex gap-2 items-center border-b border-line bg-bg px-4 py-2">
              <FileText className="shrink-0 text-muted" />
              <SelectField
                label={result.kind ? result.kind + " file" : "Skill file"}
                className="max-w-[560px] min-w-0"
                value={file}
                onChange={setFile}
                options={result.files}
              />
              <small className="ml-auto whitespace-nowrap">
                {result.files.length.toLocaleString()}{" "}
                {result.files.length === 1 ? "file" : "files"}
              </small>
            </div>
            <Document
              key={file}
              machine={machine}
              entry={entry}
              preview={result}
              file={file}
              main={main}
            />
          </div>
          <p className="text-sm text-muted">
            {update
              ? "Your tags, collections and deployments stay as they are. Deploy & sync then offers each deployment the update. Files you edited here can't be updated."
              : result.kind && !selected
                ? `This saves the ${what} to your library. Deploying it to a harness that uses another format translates it.`
                : `This saves every file of the ${selected || "skill"} to your library. Deploy from there to use ${selected ? "them" : "it"} in a harness.`}
          </p>
        </>
      )}
      {!paths && (siblings.length > 0 || similar.length > 0) && (
        <div className="mt-7">
          <div className={cn(line, "mb-4 flex-wrap")}>
            <h2 className="text-lg">
              {siblings.length ? "From the same repo" : `Similar ${what}s`}
              <em>
                {siblings.length < otherPaths.length
                  ? `${siblings.length} of ${otherPaths.length}`
                  : siblings.length || similar.length}
              </em>
            </h2>
            {otherPaths.length > limit && (
              <button
                className="text-purple"
                aria-expanded={expanded}
                onClick={() => setExpanded(!expanded)}
              >
                {expanded ? "Show fewer" : "See all from this repo"}
              </button>
            )}
            <ViewToggle view={view} onChange={setView} className="ml-auto" />
          </div>
          {siblings.length > 0 && <Cards {...actions} entries={siblings} />}
          {siblings.length > 0 && similar.length > 0 && (
            <h2 className="mb-4 mt-7 text-lg">
              Similar {what}s<em>{similar.length}</em>
            </h2>
          )}
          {similar.length > 0 && <Cards {...actions} entries={similar} />}
        </div>
      )}
    </>
  );
}

function Document({
  machine,
  entry,
  preview,
  file,
  main,
}: {
  machine: Machine;
  entry: Entry;
  preview: Preview;
  file: string;
  main: string;
}) {
  const [text, setText] = useState<string | null>(
    file === main ? preview.document : "Loading file…",
  );
  useEffect(() => {
    if (file === main) return;
    let current = true;
    call<Preview>(machine, {
      action: "browse",
      repo: entry.repo,
      revision: preview.revision,
      name: entry.name,
      paths: [preview.path],
      file,
    })
      .then((data) => {
        if (current) setText(data.document);
      })
      .catch((e) => {
        if (current) setText(String(e));
      });
    return () => {
      current = false;
    };
  }, [machine, entry, preview, file, main]);
  return (
    <pre
      tabIndex={0}
      className="m-0 max-h-[45vh] overflow-auto p-5 text-sm leading-relaxed whitespace-pre-wrap wrap-anywhere"
    >
      {text ??
        "Binary file. It can't be previewed here and will be installed as is."}
    </pre>
  );
}
