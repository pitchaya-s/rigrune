import { MessagesSquare, RefreshCw, Search } from "lucide-react";
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { Count } from "../components/Count";
import { SelectField } from "../components/FilterMenu";
import {
  alert,
  bareInput,
  cn,
  empty,
  inputBox,
  line,
  outline,
  primary,
} from "../components/ui";
import {
  DetailsButton,
  NavigationButton,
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
  notice,
}: {
  machine: Machine;
  snapshot: Snapshot;
  notice?: ReactNode;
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
  const projects = found?.projects ?? [];
  const twice = (name: string) =>
    projects.filter((p) => p.name === name).length > 1;
  const chosen = projects.some((p) => p.path === project);

  if (found?.off)
    return (
      <>
        <div className={cn(line, "h-15 justify-start gap-2.5 px-6.5")}>
          <NavigationButton />
          <h1 className="text-base font-semibold tracking-normal">Sessions</h1>
        </div>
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
        <div
          className={cn(
            line,
            "flex-wrap justify-start gap-2.5 px-6.5 py-3 max-[1150px]:px-3.5",
          )}
        >
          <NavigationButton />
          <h1 className="text-base font-semibold tracking-normal">Sessions</h1>
          {found && (
            <Count total={found.all} shown={found.total} noun="session" />
          )}
          <div
            className={cn(
              inputBox,
              "w-72 max-w-full min-w-32 @max-[900px]:w-48 @max-[680px]:flex-1",
            )}
          >
            <Search />
            <input
              type="search"
              aria-label="Search sessions"
              className={cn(bareInput, "min-w-0 flex-1")}
              value={query}
              placeholder="Search sessions"
              onChange={(e) => {
                setQuery(e.target.value);
                setLimit(FIRST);
              }}
            />
          </div>
          {/* A row of their own once space is short. */}
          <div className="contents @max-[680px]:order-last @max-[680px]:flex @max-[680px]:basis-full @max-[680px]:gap-2.5">
            {visible.length > 1 && (
              <SelectField
                className="w-auto max-w-45"
                label="Harness"
                value={harness}
                options={[
                  { value: "", label: "All harnesses" },
                  ...visible.map(({ name }) => ({ value: name, label: name })),
                ]}
                onChange={setHarness}
              />
            )}
            {(projects.length > 1 || project) && (
              <SelectField
                className="w-auto max-w-45"
                label="Project"
                value={project}
                options={[
                  { value: "", label: "All projects" },
                  ...(project && !chosen
                    ? [{ value: project, label: folderOf(project) }]
                    : []),
                  ...projects.map(({ path, name }) => ({
                    value: path,
                    label: twice(name)
                      ? path.replace(snapshot.home + "/", "~/")
                      : name,
                  })),
                ]}
                onChange={setProject}
              />
            )}
          </div>
          <div className="ml-auto flex shrink-0 items-center gap-1">
            <button
              className="text-muted hover:text-ink"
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
          </div>
        </div>
        {notice}
        {error && (
          <p
            role="alert"
            className={cn(alert, "mx-6.5 mt-0 mb-3 max-[1150px]:mx-3.5")}
          >
            {error}
          </p>
        )}
        {!!found?.left && (
          <p
            role="status"
            className="m-0 border-b border-line px-6.5 py-1.5 text-sm text-muted max-[1150px]:px-3.5"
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
          className="w-[clamp(385px,46%,680px)] max-w-[60%] @max-[755px]/workspace:absolute @max-[755px]/workspace:inset-y-0 @max-[755px]/workspace:right-0 @max-[755px]/workspace:z-10 @max-[755px]/workspace:w-[440px] @max-[755px]/workspace:max-w-full @max-[755px]/workspace:shadow-xl"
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
