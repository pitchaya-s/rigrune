import { CollectionReview } from "./CollectionReview";
import { useState } from "react";
import {
  ArrowLeft,
  ArrowRight,
  Compass,
  FolderGit2,
  FileJson,
  RefreshCw,
} from "lucide-react";
import { Marketplace } from "./Marketplace";
import { serverName, type Entry } from "./catalog";
import { call, checkSnapshot, local, type Machine } from "../lib/hosts";
import { toggle, type Snapshot } from "../lib/types";
import {
  alert,
  change,
  cn,
  goBack,
  line,
  option,
  placeholder,
  primary,
  tab,
  tabs,
} from "../components/ui";

// Each source shows a narrow panel below the tabs.
const panel = "max-w-[850px] [&>h2+p]:mx-0 [&>h2+p]:mt-1 [&>h2+p]:mb-3";
const panelButton = "flex-none whitespace-nowrap";

type Tree = { paths: string[]; revision: string };
type Pack = {
  format: number;
  origin?: string;
  skills: Record<string, Record<string, string>>;
  servers: Record<string, unknown>;
};
type Input = {
  machine: Machine;
  known: Machine[];
  snapshot: Snapshot;
  ids: string[];
  collection: string;
  sharing: boolean;
  setWorking?: (busy: boolean) => void;
  done: (snapshot: Snapshot, group: string) => void;
};
const sources = ["Browse", "GitHub", "Import JSON", "Updates"];
const icons = [Compass, FolderGit2, FileJson, RefreshCw];
export function Exchange({
  machine,
  known,
  snapshot,
  ids,
  collection,
  sharing,
  setWorking,
  done,
}: Input) {
  const [source, setSource] = useState(sources[0]);
  const [query, setQuery] = useState("");
  const [group, setGroup] = useState(collection || "Imported");
  const [repo, setRepo] = useState("");
  const [tree, setTree] = useState<Tree>();
  const [paths, setPaths] = useState<string[]>([]);
  const [review, setReview] = useState("");
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  const [target, setTarget] = useState(machine.alias);
  const [filter, setFilter] = useState("");
  const [prior, setPrior] = useState("");
  const [remoteSnapshot, setRemoteSnapshot] = useState<Snapshot>();
  const [sent, setSent] = useState("");
  const machines = [local, ...known];
  const label = (alias: string) => alias || "This computer";
  const withProgress = async (f: () => Promise<void>) => {
    setWorking?.(true);
    setBusy(true);
    setMessage("");
    setSent("");
    try {
      await f();
    } catch (e) {
      setMessage(String(e));
    } finally {
      setWorking?.(false);
      setBusy(false);
    }
  };
  const stage = (pack: Pack) => {
    setReview(JSON.stringify(pack, null, 2));
    setPrior("");
  };
  const check = (entry: Snapshot["imports"][number]) =>
    withProgress(async () => {
      const repo = entry.origin!.split("@")[0];
      const result = await call<{ package: Pack }>(machine, {
        action: "browse",
        repo,
        paths: entry.paths,
      });
      if (result.package.origin === entry.origin) {
        setSent("Already at the latest commit.");
        return;
      }
      setTarget(machine.alias);
      setGroup(entry.group);
      stage(result.package);
      setPrior(entry.path);
    });
  const changeDestination = (alias: string) =>
    withProgress(async () => {
      const dest = machines.find((m) => m.alias === alias)!;
      if (alias !== machine.alias)
        setRemoteSnapshot(
          checkSnapshot(await call<Snapshot>(dest, { action: "scan" })),
        );
      setPrior("");
      setTarget(alias);
    });
  const destination = target === machine.alias ? snapshot : remoteSnapshot!;

  const remote = (entry: Entry) => {
    const name = serverName(entry);
    stage({
      format: 1,
      origin: "MCP registry / " + entry.name,
      skills: {},
      servers: { [name]: { type: "http", url: entry.url } },
    });
  };
  const browse = (value: string, entry?: Entry) =>
    withProgress(async () => {
      const repo = value
        .trim()
        .replace(/^https:\/\/github.com\//, "")
        .replace(/\/$/, "")
        .replace(/\.git$/, "");
      const tree = await call<Tree>(machine, { action: "browse", repo });
      setTree(tree);
      setRepo(repo);
      const match =
        entry &&
        tree.paths.filter((p) =>
          entry.path ? p === entry.path : p.split("/").at(-1) === entry.name,
        );
      setPaths(match?.length === 1 ? match : []);
      setFilter("");
    });
  const preview = (save: (plan: import("../lib/types").Plan) => void) =>
    withProgress(async () => {
      const dest = machines.find((m) => m.alias === target)!;
      save(
        await call(dest, {
          action: "merge",
          package: JSON.parse(review),
          group,
        }),
      );
    });
  const apply = (reviewId?: string) =>
    withProgress(async () => {
      const dest = machines.find((m) => m.alias === target)!;
      const pack = JSON.parse(review);
      const next = await call<Snapshot>(dest, {
        action: reviewId ? "merge" : prior ? "update" : "import",
        review: reviewId,
        source: prior || undefined,
        version: destination.version,
        package: pack,
        group,
      });
      checkSnapshot(next);
      if (target === machine.alias) {
        done(next, next.catalog.groups.includes(group) ? group : "");
      } else {
        setRemoteSnapshot(next);
        setReview("");
        setPrior("");
        setSent(
          (prior ? "Updated the import on " : "Added " + group + " to ") +
            label(target) +
            ". No harness was activated.",
        );
      }
    });
  return (
    <fieldset
      disabled={busy}
      className={cn(
        "min-w-0 border-0 p-0",
        !sharing && "mx-auto my-0 max-w-[1500px]",
      )}
    >
      {!sharing && (
        <div className={tabs}>
          <h1 className="mr-auto">Discover</h1>
          {!tree &&
            !review &&
            sources.map((t, i) => {
              const Icon = icons[i];
              return (
                <button
                  key={t}
                  className={tab}
                  aria-pressed={t === source}
                  onClick={() => {
                    if (source === t) return;
                    setSource(t);
                    setQuery("");
                    setMessage("");
                    setSent("");
                  }}
                >
                  <Icon />
                  {t}
                </button>
              );
            })}
        </div>
      )}
      {busy && (
        <p role="status" className={cn(change, "flex items-center gap-2.25")}>
          <RefreshCw className="size-3.75 animate-spin text-purple" />
          Working on {label(machine.alias)}…
        </p>
      )}
      {message && (
        <p role="alert" className={alert}>
          {message}
        </p>
      )}
      {sent && (
        <p role="status" className={change}>
          {sent}
        </p>
      )}
      {!sharing && (
        <div hidden={!!tree || !!review || source !== sources[0]}>
          <Marketplace
            machine={machine}
            items={snapshot.inventory.items}
            catalog={snapshot.catalog}
            choose={(entry) =>
              entry.repo ? browse(entry.repo, entry) : remote(entry)
            }
          />
        </div>
      )}
      {review ? (
        <>
          <CollectionReview
            review={review}
            setReview={setReview}
            target={target}
            machines={machines}
            changeDestination={changeDestination}
            group={group}
            setGroup={setGroup}
            destination={destination}
            prior={prior}
            setPrior={setPrior}
            apply={apply}
            label={label}
            preview={preview}
          />
        </>
      ) : sharing ? (
        <>
          <p>
            Build a portable copy of {ids.length} selected resources from{" "}
            {label(machine.alias)}. Select only trusted text skills and portable
            MCP definitions. Review all text, arguments and URLs for secrets.
            Environment blocks and headers in native MCP settings block
            conversion.
          </p>
          <button
            className={cn(primary, "mt-3.5")}
            onClick={() =>
              withProgress(async () =>
                stage(
                  (
                    await call<{ package: Pack }>(machine, {
                      action: "export",
                      ids,
                    })
                  ).package,
                ),
              )
            }
          >
            Review and share
          </button>
        </>
      ) : tree ? (
        <div className={panel}>
          <button
            className={cn(goBack, panelButton)}
            onClick={() => setTree(undefined)}
          >
            <ArrowLeft />
            Back to results
          </button>
          <h2 className="mt-4.5">{repo}</h2>
          {!tree.paths.length && (
            <p className={change}>
              No SKILL.md files found in this repository.
            </p>
          )}
          <p>
            {tree.paths.length} {tree.paths.length === 1 ? "skill" : "skills"} ·
            commit {tree.revision.slice(0, 10)}
          </p>
          <input
            type="search"
            aria-label="Filter skill folders"
            placeholder="Filter skill folders"
            value={filter}
            onChange={(e) => setFilter(e.target.value)}
          />
          <div className="mt-3 max-h-[40vh] overflow-auto rounded-xl border border-line">
            {tree.paths
              .filter((p) => p.toLowerCase().includes(filter.toLowerCase()))
              .map((path) => (
                <label
                  key={path}
                  className="m-0 flex flex-1 cursor-pointer items-center gap-2.5 border-b border-line px-3 py-2.25 text-sm font-medium wrap-anywhere last:border-b-0 hover:bg-bg has-checked:bg-checked hover:has-checked:bg-bg"
                >
                  <input
                    type="checkbox"
                    checked={paths.includes(path)}
                    onChange={() => setPaths(toggle(paths, path))}
                  />
                  {path}
                </label>
              ))}
          </div>
          <button
            className={cn(primary, panelButton, "mt-4")}
            disabled={!paths.length}
            onClick={() =>
              withProgress(async () =>
                stage(
                  (
                    await call<{ package: Pack }>(machine, {
                      action: "browse",
                      repo,
                      revision: tree.revision,
                      paths,
                    })
                  ).package,
                ),
              )
            }
          >
            Review {paths.length} {paths.length === 1 ? "skill" : "skills"}
            <ArrowRight />
          </button>
        </div>
      ) : (
        <div className={panel}>
          {source === sources[3] ? (
            <>
              <p>
                Check an imported GitHub source for a newer revision. The new
                files are shown for review before updating.
              </p>
              {!snapshot.imports.some((r) => r.paths.length > 0) && (
                <p className={cn(change, placeholder)}>
                  No pinned GitHub imports on this machine yet. Skills you
                  import from GitHub appear here.
                </p>
              )}
              {snapshot.imports
                .filter((r) => r.paths.length && r.origin?.includes("@"))
                .map((r) => (
                  <button
                    className={cn(option, panelButton)}
                    key={r.path}
                    onClick={() => check(r)}
                  >
                    <FolderGit2 />
                    {r.group} · {r.origin?.slice(0, -32)}
                    <ArrowRight className="ml-auto text-muted" />
                  </button>
                ))}
            </>
          ) : source === sources[2] ? (
            <>
              <p>
                Paste the exported collection here. You can review and edit it
                before saving.
              </p>
              <textarea
                aria-label="Paste collection JSON"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
              />
              <button
                className={cn(primary, panelButton, "mt-4")}
                onClick={() =>
                  withProgress(async () => stage(JSON.parse(query)))
                }
              >
                Review import
              </button>
            </>
          ) : source === sources[1] ? (
            <>
              <h2 className="mt-4.5">Browse a GitHub repository</h2>
              <p>
                Enter a public repository to select skill folders from a
                specific commit.
              </p>
              <form
                className={line}
                onSubmit={(e) => {
                  e.preventDefault();
                  void browse(query);
                }}
              >
                <input
                  type="search"
                  required
                  aria-label="GitHub repository"
                  placeholder="owner/repository"
                  value={query}
                  onChange={(e) => setQuery(e.target.value)}
                />
                <button className={cn(primary, panelButton)}>
                  <FolderGit2 />
                  Browse repository
                </button>
              </form>
            </>
          ) : null}
        </div>
      )}
    </fieldset>
  );
}
