import { WorkspaceBar } from "../components/WorkspacePanels";
import { SelectField } from "../components/FilterMenu";
import { CollectionField } from "../components/CollectionChoice";
import { DialogActions } from "../components/Dialog";
import { CollectionReview, type Hidden, type Secret } from "./CollectionReview";
import { useLayoutEffect, useRef, useState } from "react";
import {
  ArrowLeft,
  Compass,
  FolderGit2,
  FileJson,
  RefreshCw,
} from "lucide-react";
import { SkillReview, type Selection } from "./SkillReview";
import { latest, Updates, type Import, type Update } from "./Updates";
import { ViewToggle } from "../components/ViewToggle";
import { waiting } from "../deploy/updates";
import { useHarnesses, usePreferences } from "../settings/preferences";
import { Cards } from "./MarketplaceCards";
import { Marketplace } from "./Marketplace";
import {
  pathsNoun,
  repositoryEntries,
  serverName,
  type Entry,
  type Kinds,
} from "./catalog";
import {
  call,
  checkSnapshot,
  inSentence,
  local,
  type Machine,
} from "../lib/hosts";
import { toggle, type Snapshot } from "../lib/types";
import {
  alert,
  change,
  cn,
  goBack,
  line,
  primary,
  tab,
} from "../components/ui";

// Each source shows a narrow panel below the tabs.
const panel = "max-w-[850px] [&>h2+p]:mx-0 [&>h2+p]:mt-1 [&>h2+p]:mb-3";
const status = "sticky top-2 z-10 shadow-xs";
const panelButton = "flex-none whitespace-nowrap";

type Tree = { paths: string[]; revision: string; kinds?: Kinds };
type Pack = {
  format: number;
  origin?: string;
  skills: Record<string, Record<string, string>>;
  servers: Record<string, unknown>;
  agents?: Record<string, string>;
  commands?: Record<string, string>;
};
type Input = {
  machine: Machine;
  known: Machine[];
  snapshot: Snapshot;
  ids: string[];
  collection?: string;
  sharing: boolean;
  setWorking?: (busy: boolean) => void;
  /** Closes the dialog this is shown in when sharing. */
  close?: () => void;
  done: (snapshot: Snapshot, group: string, stay?: boolean) => void;
  /** Opens the deployments, for ones that an update left behind. */
  deployments?: () => void;
  /** Asks for what an MCP server needs before it can run. */
  setUp?: (entry: Entry) => void;
};
function parse(text: string): Pack {
  try {
    const pack = JSON.parse(text);
    if (pack?.format) return pack;
  } catch {
    // Reported below.
  }
  throw new Error(
    "This isn't a complete RigRune export. Copy all of the text and paste it again.",
  );
}
const sources = ["Browse", "GitHub", "Import JSON", "Updates"];
const icons = [Compass, FolderGit2, FileJson, RefreshCw];
export function Exchange({
  machine,
  known,
  snapshot,
  ids,
  collection = "",
  sharing,
  setWorking,
  close = () => {},
  done,
  deployments,
  setUp,
}: Input) {
  const [source, setSource] = useState(sources[0]);
  const [query, setQuery] = useState("");
  const [group, setGroup] = useState(collection);
  const [repo, setRepo] = useState("");
  const [tree, setTree] = useState<Tree>();
  const [paths, setPaths] = useState<string[]>([]);
  const [review, setReview] = useState("");
  const [hidden, setHidden] = useState<Hidden>();
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  const [target, setTarget] = useState(machine.alias);
  const [selection, setSelection] = useState<Selection>();
  const {
    discoverView: [view, setView],
  } = usePreferences();
  const panelRef = useRef<HTMLFieldSetElement>(null);
  const scroll = useRef(0);
  useLayoutEffect(() => {
    const main = panelRef.current?.closest("main");
    if (main) main.scrollTop = selection ? 0 : scroll.current;
  }, [selection]);
  const [prior, setPrior] = useState("");
  const [remoteSnapshot, setRemoteSnapshot] = useState<Snapshot>();
  const [sent, setSent] = useState("");
  const { enabled } = useHarnesses(snapshot.harnesses);
  const behind =
    sent.startsWith("Updated ") && target === machine.alias && deployments
      ? waiting(snapshot, enabled).length
      : 0;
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
      setMessage(String(e).replace(/^(Error: )+/, ""));
    } finally {
      setWorking?.(false);
      setBusy(false);
    }
  };
  const stage = (pack: Pack, secrets: Secret[] = [], original?: Pack) => {
    setReview(JSON.stringify(pack, null, 2));
    setPrior("");
    setHidden(
      secrets.length
        ? {
            secrets,
            text: JSON.stringify(pack, null, 2),
            original: JSON.stringify(original, null, 2),
          }
        : undefined,
    );
  };
  const check = (entry: Import, known?: Update) =>
    withProgress(async () => {
      const update = known ?? (await latest(machine, entry));
      if (!update.differences.length) {
        setSent("Already up to date.");
        return;
      }
      const repo = entry.origin!.split("@")[0];
      openSkill(
        repositoryEntries(repo, update.revision, entry.paths)[0],
        [],
        entry.paths,
        { source: entry.path, differences: update.differences },
      );
      setGroup(entry.group);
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

  const remote = (entry: Entry): Pack => ({
    format: 1,
    origin: "MCP registry / " + entry.name,
    skills: {},
    servers: { [serverName(entry)]: { type: "http", url: entry.url } },
  });
  const openSkill = (
    entry: Entry,
    matches: Entry[] = [],
    paths?: string[],
    update?: Selection["update"],
    kinds?: Kinds,
  ) => {
    if (!selection) {
      scroll.current = panelRef.current?.closest("main")?.scrollTop ?? 0;
      setTarget(machine.alias);
      setGroup(collection);
    }
    setMessage("");
    setSent("");
    setSelection({ entry, matches, paths, update, kinds });
  };
  const alias = selection ? target : machine.alias;
  const folder = selection ? group.trim() : collection;
  const install = (entry: Entry, selected?: Selection, installGroup = folder) =>
    withProgress(async () => {
      const dest = machines.find((m) => m.alias === alias)!;
      const version = (selection ? destination : snapshot).version;
      const next = checkSnapshot(
        await call<Snapshot>(
          dest,
          entry.repo
            ? {
                action: "install",
                repo: entry.repo,
                name: entry.name,
                revision: entry.revision,
                paths: selected?.paths ?? (entry.path ? [entry.path] : []),
                source: selected?.update?.source,
                version,
                group: installGroup,
              }
            : {
                action: "import",
                package: remote(entry),
                version,
                group: installGroup,
              },
        ),
      );
      if (alias === machine.alias) done(next, installGroup, true);
      else setRemoteSnapshot(next);
      if (selected) setSelection(undefined);
      const what =
        selected?.paths && selected.paths.length > 1
          ? selected.paths.length +
            " " +
            pathsNoun(selected.paths, selected.kinds)
          : (entry.title ?? entry.name);
      setSent(
        (selected?.update ? "Updated " : "Installed ") +
          what +
          (installGroup ? " in " + installGroup : "") +
          " on " +
          inSentence(alias) +
          ".",
      );
    });
  const actions = {
    inventory: (selection ? destination : snapshot).inventory,
    catalog: (selection ? destination : snapshot).catalog,
    installTarget: { group: folder, machine: inSentence(alias) },
    choose: (entry: Entry) => openSkill(entry, selection?.matches),
    install: (entry: Entry, chosen?: string) =>
      install(entry, undefined, chosen),
  };
  const browse = (value: string) =>
    withProgress(async () => {
      const repo = value
        .trim()
        .replace(/^https:\/\/github.com\//, "")
        .replace(/\/$/, "")
        .replace(/\.git$/, "");
      const tree = await call<Tree>(machine, { action: "browse", repo });
      setTree(tree);
      setRepo(repo);
      setPaths([]);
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
          (prior
            ? "Updated the import on "
            : "Added " + (group || "resources") + " to ") +
            inSentence(target) +
            ". Nothing is deployed yet.",
        );
      }
    });
  return (
    <fieldset
      ref={panelRef}
      disabled={busy}
      className={cn(
        "min-w-0 border-0 p-0",
        !sharing && "mx-auto my-0 max-w-[1500px]",
      )}
    >
      {!sharing && (
        <WorkspaceBar title="Discover">
          {sources.map((t, i) => {
            const Icon = icons[i];
            return (
              <button
                key={t}
                className={tab}
                aria-pressed={t === source}
                onClick={() => {
                  // The current tab leads back out of a review.
                  setSelection(undefined);
                  setTree(undefined);
                  setReview("");
                  setMessage("");
                  if (source === t) return;
                  setSource(t);
                  setQuery("");
                  setSent("");
                }}
              >
                <Icon />
                {t}
              </button>
            );
          })}
        </WorkspaceBar>
      )}
      {busy && (
        <p
          role="status"
          className={cn(status, change, "flex items-center gap-2.25")}
        >
          <RefreshCw className="size-3.75 animate-spin text-purple" />
          Working on {inSentence(alias)}…
        </p>
      )}
      {message && (
        <p role="alert" className={cn(status, alert, line)}>
          {message}
          <button onClick={() => setMessage("")}>Dismiss</button>
        </p>
      )}
      {sent && (
        <p role="status" className={cn(status, change, line)}>
          <span className="mr-auto">
            {sent}
            {behind > 0 &&
              (behind === 1
                ? " 1 deployment has an update waiting."
                : ` ${behind} deployments have updates waiting.`)}
          </span>
          {behind > 0 && (
            <button className="text-purple" onClick={deployments}>
              Go to deployments
            </button>
          )}
          <button onClick={() => setSent("")}>Dismiss</button>
        </p>
      )}
      {!sharing && (
        <div
          hidden={!!selection || !!tree || !!review || source !== sources[0]}
        >
          <Marketplace
            machine={machine}
            {...actions}
            inventory={snapshot.inventory}
            catalog={snapshot.catalog}
            setUp={setUp}
            choose={(entry, matches) =>
              entry.repo ? openSkill(entry, matches) : stage(remote(entry))
            }
          />
        </div>
      )}
      {selection ? (
        <SkillReview
          key={JSON.stringify(selection.entry)}
          machine={machine}
          selection={selection}
          actions={actions}
          back={() => {
            setSelection(undefined);
            setMessage("");
          }}
          save={(entry) => install(entry, selection)}
          controls={
            selection.update ? (
              <small>
                {group ? group + " on " + inSentence(target) : label(target)}
              </small>
            ) : (
              <>
                <label className="m-0 w-44 min-w-0 text-xs">
                  Destination
                  <SelectField
                    label="Destination"
                    className="mt-1.5"
                    value={target}
                    onChange={changeDestination}
                    options={machines.map(({ alias }) => ({
                      value: alias,
                      label: label(alias),
                    }))}
                  />
                </label>
                <div className="w-44 text-xs">
                  <CollectionField
                    optional
                    catalog={destination.catalog}
                    value={group}
                    choose={setGroup}
                  />
                </div>
              </>
            )
          }
        />
      ) : review ? (
        <>
          <CollectionReview
            review={review}
            setReview={setReview}
            target={target}
            from={machine.alias}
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
            sharing={sharing}
            hidden={hidden}
          />
        </>
      ) : sharing ? (
        <>
          <p>
            This puts a copy into text that you can send to someone or save on
            another machine. You read it through first. An MCP server with a key
            in its settings can't be shared. Refer to an environment variable
            there instead, such as <code>{"${API_KEY}"}</code>.
          </p>
          <DialogActions cancel={close} busy={busy}>
            <button
              className={primary}
              onClick={() =>
                withProgress(async () => {
                  const { package: original } = await call<{ package: Pack }>(
                    machine,
                    { action: "export", ids },
                  );
                  // This device decides, wherever the resources come from.
                  const safe = await call<{ package: Pack; secrets: Secret[] }>(
                    local,
                    { action: "filter", package: original },
                  );
                  stage(safe.package, safe.secrets, original);
                })
              }
            >
              Review and share
            </button>
          </DialogActions>
        </>
      ) : tree ? (
        <div>
          <button className={goBack} onClick={() => setTree(undefined)}>
            <ArrowLeft /> Back to GitHub
          </button>
          <div className={cn(line, "my-4 flex-wrap")}>
            <h2>
              {repo}
              <em>{tree.paths.length}</em>
            </h2>
            <small>Commit {tree.revision.slice(0, 10)}</small>
            <ViewToggle view={view} onChange={setView} className="ml-auto" />
            <button
              className={primary}
              disabled={!paths.length}
              onClick={() =>
                openSkill(
                  repositoryEntries(repo, tree.revision, paths, tree.kinds)[0],
                  [],
                  paths,
                  undefined,
                  tree.kinds,
                )
              }
            >
              Review {paths.length}{" "}
              {paths.length ? pathsNoun(paths, tree.kinds) : "skills"}
            </button>
          </div>
          {!tree.paths.length && (
            <p className={change}>
              No skills, agents or commands found in this repository.
            </p>
          )}
          <Cards
            {...actions}
            entries={repositoryEntries(
              repo,
              tree.revision,
              tree.paths,
              tree.kinds,
            )}
            selection={{
              paths,
              toggle: (path) => setPaths(toggle(paths, path)),
            }}
          />
        </div>
      ) : (
        <div className={panel}>
          {source === sources[3] ? (
            <Updates machine={machine} snapshot={snapshot} review={check} />
          ) : source === sources[2] ? (
            <>
              <p>
                Paste the text someone shared with you, or the output of{" "}
                <code>rigrune pack</code>. You read it through before anything
                is saved.
              </p>
              <textarea
                aria-label="Paste collection JSON"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
              />
              <button
                className={cn(primary, panelButton, "mt-4")}
                disabled={!query.trim()}
                onClick={() => withProgress(async () => stage(parse(query)))}
              >
                Review import
              </button>
            </>
          ) : source === sources[1] ? (
            <>
              <h2 className="mt-4.5">Browse a GitHub repository</h2>
              <p>
                Enter a public repository to select skills, agents and commands
                from a specific commit.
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
