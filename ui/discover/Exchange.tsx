import { Pane, PaneHeading, PaneItem } from "../components/Pane";
import { PageHeader } from "../components/WorkspacePanels";
import { SelectField } from "../components/FilterMenu";
import { CollectionField } from "../components/CollectionChoice";
import { DialogActions } from "../components/Dialog";
import { CollectionReview, type Hidden, type Secret } from "./CollectionReview";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import {
  Blocks,
  Bot,
  Compass,
  FileJson,
  FolderCode,
  FolderGit2,
  Puzzle,
  RefreshCw,
  Server,
  SquareTerminal,
  Webhook,
} from "lucide-react";
import { ProjectFiles } from "./ProjectFiles";
import { ProjectReview, type Installed } from "./ProjectReview";
import { RepositoryContents, type Tree } from "./RepositoryContents";
import { SkillReview, type Selection } from "./SkillReview";
import { latest, Updates, type Import, type Update } from "./Updates";
import { deployments as projectRows, waiting } from "../deploy/updates";
import type { Row } from "../deploy/stations";
import { useHarnesses, usePreferences } from "../settings/preferences";
import { Marketplace, searchable } from "./Marketplace";
import { inUse } from "./recommendations";
import { allSources, sourceKinds } from "./sources";
import {
  pathsNoun,
  repositoryEntries,
  serverName,
  type Entry,
  type EntryKind,
  type Kinds,
} from "./catalog";
import {
  call,
  checkSnapshot,
  inSentence,
  local,
  type Machine,
} from "../lib/hosts";
import type { Snapshot } from "../lib/types";
import { alert, change, cn, line, primary } from "../components/ui";

// Each source shows a narrow panel below the header.
const panel = "max-w-[850px] [&>p:first-child]:mt-0";
const status = "sticky top-2 z-10 mb-3 shadow-xs";
const panelButton = "flex-none whitespace-nowrap";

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
  /** A search that another page asked for, or an entry to open. */
  search?: { query: string; entry?: Entry };
  setWorking?: (busy: boolean) => void;
  /** Closes the dialog this is shown in when sharing. */
  close?: () => void;
  done: (snapshot: Snapshot, group: string, stay?: boolean) => void;
  /** Opens the deployments, for ones that an update left behind. */
  deployments?: () => void;
  /** Opens the review of these deployments, or a row to choose from. */
  deploy?: (rows: Row[], installed: Installed) => void;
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
/** Where to look online, all at once or for one type. */
const kindIcons: Record<EntryKind, typeof Compass> = {
  Skill: Blocks,
  MCP: Server,
  Agent: Bot,
  Command: SquareTerminal,
  Hook: Webhook,
  Plugin: Puzzle,
};
const forYou = "For you";
/** Every other place in the sidebar, with the name of its page. */
const sources = {
  GitHub: ["GitHub repository", FolderGit2],
  "Import JSON": ["Import JSON", FileJson],
  "Project setup": ["Project setup", FolderCode],
  Updates: ["Updates", RefreshCw],
} as const;
type Source = typeof forYou | EntryKind | keyof typeof sources;
const isPage = (source: Source): source is keyof typeof sources =>
  source in sources;
export function Exchange({
  machine,
  known,
  snapshot,
  ids,
  collection = "",
  sharing,
  search,
  setWorking,
  close = () => {},
  done,
  deployments,
  deploy,
  setUp,
}: Input) {
  const [source, setSource] = useState<Source>(forYou);
  const [query, setQuery] = useState("");
  const [group, setGroup] = useState(collection);
  const [repo, setRepo] = useState("");
  const [tree, setTree] = useState<Tree>();
  const [paths, setPaths] = useState<string[]>([]);
  const [project, setProject] = useState("");
  /** The plugin whose folder `tree` lists. */
  const [plugin, setPlugin] = useState<Entry>();
  const [review, setReview] = useState("");
  const [hidden, setHidden] = useState<Hidden>();
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  const [target, setTarget] = useState(machine.alias);
  const [selection, setSelection] = useState<Selection>();
  const panelRef = useRef<HTMLFieldSetElement>(null);
  const scroll = useRef(0);
  useLayoutEffect(() => {
    const main = panelRef.current?.closest("main");
    if (main) main.scrollTop = selection || tree ? 0 : scroll.current;
  }, [selection, tree]);
  const [prior, setPrior] = useState("");
  const [remoteSnapshot, setRemoteSnapshot] = useState<Snapshot>();
  const [sent, setSent] = useState("");
  useEffect(() => {
    if (!search) return;
    setSource(forYou);
    setSelection(undefined);
    setTree(undefined);
    setReview("");
    if (search.entry) openEntry(search.entry);
  }, [search]);
  const used = useMemo(() => inUse(snapshot), [snapshot]);
  const { enabled } = useHarnesses(snapshot.harnesses);
  const { searchSources } = usePreferences();
  const listed = allSources
    .filter((key) => searchSources[key][0])
    .flatMap((key) => sourceKinds[key]);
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
    origin: (entry.sources?.[0] ?? "MCP Registry") + " / " + entry.name,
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
      if (!tree)
        scroll.current = panelRef.current?.closest("main")?.scrollTop ?? 0;
      setTarget(machine.alias);
      setGroup(collection);
    }
    setMessage("");
    setSent("");
    setSelection({ entry, matches, paths, update, kinds });
  };
  const openEntry = (entry: Entry, matches?: Entry[]) => {
    if (entry.kind === "Plugin") openPlugin(entry);
    else if (entry.repo) openSkill(entry, matches);
    else if (entry.setup && setUp) setUp(entry);
    else stage(remote(entry));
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
      setPlugin(undefined);
    });
  const openPlugin = (entry: Entry) =>
    withProgress(async () => {
      const tree = await call<Tree>(machine, {
        action: "browse",
        repo: entry.repo,
        revision: entry.revision,
        plugin: entry.path,
      });
      scroll.current = panelRef.current?.closest("main")?.scrollTop ?? 0;
      setTree(tree);
      setRepo(entry.repo!);
      setPaths(tree.paths);
      setPlugin(entry);
    });
  const installProject = async (request: object, installed: Installed) => {
    let saved = false;
    await withProgress(async () => {
      const next = checkSnapshot(await call<Snapshot>(machine, request));
      saved = true;
      done(next, installed.group, true);
      setProject("");
      const rows = projectRows({ machine, data: next }, installed);
      if (rows.length || !installed.harnesses.length) deploy?.(rows, installed);
      else
        setSent(
          `${installed.group} has everything the project asks for, and it is deployed there.`,
        );
    });
    return saved;
  };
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
  const go = (next: Source) => {
    // The current place leads back out of a review.
    setSelection(undefined);
    setTree(undefined);
    setProject("");
    setReview("");
    setMessage("");
    if (source === next) return;
    setSource(next);
    setSent("");
    if (isPage(source) || isPage(next)) setQuery("");
    scroll.current = 0;
    panelRef.current?.closest("main")?.scrollTo(0, 0);
  };
  const item = (
    id: Source,
    label: string,
    Icon: typeof Compass,
    disabled = false,
  ) => (
    <PaneItem
      key={id}
      icon={<Icon />}
      label={label}
      current={source === id}
      disabled={busy || disabled}
      title={disabled ? "No search source in Settings lists these" : undefined}
      onClick={() => go(id)}
    />
  );
  const place = (id: keyof typeof sources) =>
    item(id, id, sources[id][1] as typeof Compass);
  const browsing = !selection && !tree && !review && !isPage(source);
  const messages = (
    <>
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
    </>
  );
  return (
    <fieldset ref={panelRef} disabled={busy} className="min-w-0 border-0 p-0">
      {sharing ? (
        messages
      ) : (
        <>
          <Pane title="Discover">
            {item(forYou, forYou, Compass)}
            {(Object.keys(searchable) as EntryKind[]).map((kind) =>
              item(
                kind,
                searchable[kind],
                kindIcons[kind],
                !listed.includes(kind),
              ),
            )}
            <PaneHeading>Add from</PaneHeading>
            {place("GitHub")}
            {place("Import JSON")}
            {place("Project setup")}
            <PaneHeading>In your library</PaneHeading>
            {place("Updates")}
          </Pane>
          {!browsing && (
            <PageHeader
              scrolls
              title={
                isPage(source)
                  ? sources[source][0]
                  : source === forYou
                    ? forYou
                    : searchable[source]
              }
              below={messages}
            />
          )}
        </>
      )}
      {!sharing && (
        <div hidden={!browsing}>
          <Marketplace
            machine={machine}
            asked={search?.entry ? undefined : search}
            kind={isPage(source) || source === forYou ? undefined : source}
            showAll={() => {
              if (!isPage(source)) setSource(forYou);
            }}
            messages={browsing && messages}
            {...actions}
            inventory={snapshot.inventory}
            used={used}
            catalog={snapshot.catalog}
            setUp={setUp}
            choose={openEntry}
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
        <RepositoryContents
          repo={repo}
          tree={tree}
          plugin={plugin}
          paths={paths}
          setPaths={setPaths}
          back={() => setTree(undefined)}
          review={() =>
            openSkill(
              repositoryEntries(repo, tree.revision, paths, tree.kinds)[0],
              [],
              paths,
              undefined,
              tree.kinds,
            )
          }
          actions={{ ...actions, setUp }}
        />
      ) : project ? (
        <ProjectReview
          machine={machine}
          snapshot={snapshot}
          folder={project}
          back={() => {
            setProject("");
            setMessage("");
          }}
          install={installProject}
        />
      ) : (
        <div className={panel}>
          {source === "Project setup" ? (
            <ProjectFiles
              snapshot={snapshot}
              open={(folder) => {
                setSent("");
                setProject(folder);
              }}
            />
          ) : source === "Updates" ? (
            <Updates machine={machine} snapshot={snapshot} review={check} />
          ) : source === "Import JSON" ? (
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
          ) : source === "GitHub" ? (
            <>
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
