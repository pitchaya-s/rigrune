import { Folder, MessagesSquare, RefreshCw, Search } from "lucide-react";
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { Count } from "../components/Count";
import { Filter } from "../components/FilterMenu";
import { Pane, PaneHeading, PaneItem } from "../components/Pane";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import { SearchBox } from "../components/SearchBox";
import {
  alert,
  cn,
  empty,
  gutter,
  headerButton,
  outline,
  primary,
  toolbar,
} from "../components/ui";
import {
  DetailsButton,
  PageHeader,
  ResizablePanel,
} from "../components/WorkspacePanels";
import { settled } from "../lib/devicePreferences";
import { call, inSentence, type Machine } from "../lib/hosts";
import type { Snapshot } from "../lib/types";
import { useHarnesses, usePreferences } from "../settings/preferences";
import {
  folderOf,
  keyOf,
  listSessions,
  wordsOf,
  type Found,
  type Session,
} from "./search";
import { SessionTable } from "./SessionTable";
import { Transcript } from "./Transcript";

const FIRST = 100;

/** Search what people and agents wrote in every harness, and go on with it. */
export function Sessions({
  machine,
  snapshot,
  places,
}: {
  machine: Machine;
  snapshot: Snapshot;
  /** What the sidebar shows above the projects. */
  places: (project: string, reset: () => void) => ReactNode;
}) {
  const { visible } = useHarnesses(snapshot.harnesses);
  const {
    searchSessions: [, setSearching],
  } = usePreferences();
  const [found, setFound] = useState<Found>();
  const [error, setError] = useState("");
  const [query, setQuery] = useState("");
  const [asked, ask] = useState("");
  const [harness, setHarness] = useState("");
  const [project, setProject] = useState("");
  const [limit, setLimit] = useState(FIRST);
  const [selection, select] = useState<Session>();
  const [collapsed, collapse] = useState(false);
  const [revision, refresh] = useState(0);
  const reload = () => refresh((n) => n + 1);
  useEffect(() => {
    const timer = setTimeout(() => ask(query.trim()), query ? 180 : 0);
    return () => clearTimeout(timer);
  }, [query]);
  const names = visible.map(({ name }) => name).join(",");
  useEffect(() => {
    let live = true;
    async function read() {
      // Each answer has more of the older sessions, until none are left.
      for (let more = true; more && live;) {
        const data = await call<Found>(
          machine,
          listSessions({
            query: asked,
            harnesses: harness ? [harness] : names.split(",").filter(Boolean),
            project: project || null,
            limit,
          }),
        );
        if (!live) return;
        setFound(data);
        setError("");
        more = data.left > 0;
      }
    }
    read().catch((e) => live && setError(String(e)));
    return () => {
      live = false;
    };
  }, [machine, names, asked, harness, project, limit, revision]);
  // Harnesses write while they work.
  useEffect(() => {
    addEventListener("focus", reload);
    return () => removeEventListener("focus", reload);
  }, []);

  const words = useMemo(() => wordsOf(asked), [asked]);
  const sessions = found?.sessions ?? [];
  // It stays open when a search leaves it out.
  const opened =
    sessions.find((s) => selection && keyOf(s) === keyOf(selection)) ??
    selection;
  const open = (session: Session) => {
    collapse(false);
    select(session);
  };
  const clear = () => {
    setQuery("");
    setHarness("");
    setProject("");
  };
  const filtered = !!(asked || harness || project);
  const listed = found?.projects ?? [];
  const projects = listed.some((p) => p.path === project)
    ? listed
    : [
        ...(project
          ? [{ path: project, name: folderOf(project), count: 0 }]
          : []),
        ...listed,
      ];
  const twice = (name: string) =>
    projects.filter((p) => p.name === name).length > 1;
  const pane = (
    <Pane title="Sessions">
      {places(project, () => setProject(""))}
      {projects.length > 0 && <PaneHeading>Projects</PaneHeading>}
      {projects.map(({ path, name, count }) => (
        <PaneItem
          key={path}
          icon={<Folder />}
          label={twice(name) ? path.replace(snapshot.home + "/", "~/") : name}
          title={path}
          count={count}
          current={project === path}
          onClick={() => {
            setProject(path);
            setLimit(FIRST);
          }}
        />
      ))}
    </Pane>
  );
  const title = project ? folderOf(project) : "All sessions";

  if (found?.off)
    return (
      <>
        {pane}
        <PageHeader title={title} />
        <div className={cn(empty, "max-w-[430px]")}>
          <MessagesSquare />
          <h2>Session search is off on {inSentence(machine.alias)}</h2>
          <p>
            Turn it on to search, read and resume the sessions of all your
            harnesses. RigRune keeps a copy of the messages on{" "}
            {machine.alias ? "that" : "this"} computer for it, without secrets.
          </p>
          {machine.alias ? (
            <p>
              Run <code>rigrune settings set sessions:search on</code> there.
            </p>
          ) : (
            <button
              className={primary}
              onClick={() => {
                setSearching(true);
                void settled().then(reload);
              }}
            >
              Turn on
            </button>
          )}
        </div>
      </>
    );
  return (
    <div className="@container/workspace relative flex min-h-0 flex-1">
      <div className="@container flex min-w-0 flex-1 flex-col">
        {pane}
        <PageHeader
          title={title}
          beside={
            !!found?.all && (
              <Count
                total={project ? found.total : found.all}
                shown={found.total}
                noun="session"
              />
            )
          }
        >
          <button
            className={headerButton}
            title="Refresh"
            aria-label="Refresh"
            onClick={reload}
          >
            <RefreshCw />
          </button>
          {(!opened || collapsed) && (
            <DetailsButton
              disabled={!opened && !sessions.length}
              onClick={() => open(opened ?? sessions[0])}
            />
          )}
        </PageHeader>
        {!!found?.all && (
          <div className={cn(toolbar, gutter)}>
            <SearchBox
              label="Search sessions"
              value={query}
              onChange={(value) => {
                setQuery(value);
                setLimit(FIRST);
              }}
            />
            {visible.length > 1 && (
              <Filter
                name="Harness"
                label="Filter by harness"
                value={harness}
                options={[
                  { value: "", label: "All harnesses" },
                  ...visible.map(({ name }) => ({
                    value: name,
                    label: name,
                    icon: <HarnessLogo name={name} />,
                  })),
                ]}
                onChange={setHarness}
              />
            )}
          </div>
        )}
        {error && (
          <p
            role="alert"
            className={cn(alert, "mx-6.5 mt-0 mb-3 max-[1150px]:mx-4")}
          >
            {error}
          </p>
        )}
        {!!found?.left && (
          <p
            role="status"
            className="m-0 border-b border-line px-6.5 py-1.5 text-sm text-muted max-[1150px]:px-4"
          >
            Reading older sessions, {found.left.toLocaleString()} left…
          </p>
        )}
        <div className="flex-1 overflow-auto [scrollbar-width:thin]">
          {!found && !error && (
            <p className="px-6.5 text-sm text-muted">Reading session logs…</p>
          )}
          {found && !found.left && !found.total && !filtered && (
            <div className={cn(empty, "max-w-[430px]")}>
              <MessagesSquare />
              <h2>No sessions yet</h2>
              <p>
                What you and your agents write shows up here, from every harness
                on {inSentence(machine.alias)}. Search it, read it, and go on
                where you left off.
              </p>
            </div>
          )}
          {sessions.length > 0 && (
            <SessionTable
              sessions={sessions}
              words={words}
              current={collapsed || !opened ? undefined : keyOf(opened)}
              open={open}
            />
          )}
          {found && !found.total && filtered && (
            <div className={empty}>
              <Search />
              <h2>No matching sessions</h2>
              <p>A session has to have all of the words. Try fewer.</p>
              <button className={outline} onClick={clear}>
                Clear filters
              </button>
            </div>
          )}
          {found && found.total > sessions.length && (
            <button
              className="my-2 ml-4 text-purple"
              onClick={() => setLimit(limit * 3)}
            >
              Show more
            </button>
          )}
        </div>
      </div>
      {opened && !collapsed && (
        <ResizablePanel
          name="session"
          className="w-[clamp(340px,46%,680px)] max-w-[60%] @max-[690px]/workspace:absolute @max-[690px]/workspace:inset-y-0 @max-[690px]/workspace:right-0 @max-[690px]/workspace:z-10 @max-[690px]/workspace:w-[440px] @max-[690px]/workspace:max-w-full @max-[690px]/workspace:shadow-xl"
        >
          <Transcript
            key={keyOf(opened)}
            machine={machine}
            home={snapshot.home}
            session={opened}
            words={words}
            close={() => collapse(true)}
          />
        </ResizablePanel>
      )}
    </div>
  );
}
