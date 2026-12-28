import type { Entry } from "../discover/catalog";
import { Prose } from "../components/Prose";
import {
  NavigationPanel,
  PageNotice,
  ResizablePanel,
} from "../components/WorkspacePanels";
import { RefreshCw } from "lucide-react";
import { useEffect, useState } from "react";
import { RuneMark } from "../components/RuneMark";
import { alert, cn, outline, workspacePage } from "../components/ui";
import { Workspace, type Mode } from "../deploy/Workspace";
import type { Row } from "../deploy/stations";
import { Exchange } from "../discover/Exchange";
import { checkSnapshot, type Machine } from "../lib/hosts";
import { type Target } from "../lib/types";
import { useHarnesses, usePreferences } from "../settings/preferences";
import { Settings } from "../settings/Settings";
import { McpPage } from "./McpPage";
import { Memory } from "../memory/Memory";
import { Sessions } from "../sessions/Sessions";
import { Usage } from "../usage/Usage";
import { AddMachineDialog } from "./AddMachineDialog";
import { LibraryDialogs } from "./LibraryDialogs";
import { LibraryPage } from "./LibraryPage";
import { MachineMenu } from "./MachinePicker";
import { all } from "./navigation";
import { QuickOpen } from "./QuickOpen";
import { Sidebar } from "./Sidebar";
import { useActivity } from "../library/activity";
import { useLibrary } from "./useLibrary";
import { useLibraryWorkspace } from "./useLibraryWorkspace";
import { useNavigation } from "./useNavigation";

// Discover and Deploy scroll as whole pages beside the sidebar.
const pageClass = cn(
  workspacePage,
  "col-[2/-1] row-[1/-1] motion-full:animate-page-in",
);
export function App() {
  const library = useLibrary();
  const [hidden, setHidden] = useState(false);
  const {
    machine,
    known,
    remember,
    snapshot: source,
    setSnapshot,
    problem,
    setProblem,
    busy,
    setBusy,
    load,
    openMachine,
    switchMachine,
    refresh,
  } = library;
  const layout = useHarnesses(source?.harnesses ?? []);
  const navigation = useNavigation({ busy, ready: !!source, load, setProblem });
  const {
    page,
    changePage,
    visited,
    setVisited,
    settings,
    showSettings,
    closeSettings,
    finding,
    setFinding,
  } = navigation;
  const [addingMachine, setAddingMachine] = useState(false);
  const [mode, setMode] = useState<Mode>("Deploy");
  // Deployments chosen elsewhere, to review on the Deploy tab.
  const [staged, setStaged] = useState<Row[]>();
  const [server, setServer] = useState<string>();
  // An MCP server from Discover that needs its variables filled in.
  const [setup, setSetup] = useState<Entry>();
  const [activation, setActivation] = useState<Target>();
  const {
    hiddenCollections: [hiddenCollections, setHiddenCollections],
  } = usePreferences();
  const showSwitch = (target?: Target, reveal?: string) => {
    if (reveal && hiddenCollections.includes(reveal))
      setHiddenCollections(hiddenCollections.filter((g) => g !== reveal));
    setActivation(target);
    setMode("Deploy");
    changePage("deploy");
  };
  const activity = useActivity(
    machine,
    layout.visible.map((h) => h.name),
    source,
  );
  const model = useLibraryWorkspace(
    library,
    navigation,
    layout,
    activation,
    setActivation,
    showSwitch,
    activity.data,
  );
  const creating = model?.dialogs.modal === "create";
  useEffect(() => {
    if (!creating) setSetup(undefined);
  }, [creating]);
  // Pick up edits made in another program. Leave the page alone while an
  // open editor, plan or settings panel depends on the last scan.
  const settled = page !== "deploy" && !settings && !model?.editor.item;
  useEffect(() => {
    if (!settled) return;
    addEventListener("focus", refresh);
    return () => removeEventListener("focus", refresh);
  }, [settled, refresh]);
  if (!model || !source)
    return (
      <div
        className="flex h-full flex-wrap items-center justify-center gap-3 text-muted"
        aria-busy={!problem}
      >
        <RuneMark />
        {problem ? (
          <>
            <p
              role="alert"
              className={cn(alert, "max-w-[520px] basis-full text-center")}
            >
              <Prose>{problem}</Prose>
            </p>
            <button className={outline} onClick={() => load()}>
              <RefreshCw />
              Retry
            </button>
          </>
        ) : (
          "Reading your library…"
        )}
      </div>
    );
  const {
    snapshot,
    group,
    setLastSort,
    index: { inView },
    filters: { view },
    selection: { selected, setSelected },
    dialogs: { modal, setModal, open },
    actions: {
      savePaths,
      navigate,
      organize,
      collectionMenu,
      moveCollection,
      pinCollection,
      orderCollections,
    },
  } = model;
  async function connect(next: Machine) {
    if (!(await switchMachine(next))) return false;
    showLibrary();
    return true;
  }
  function showLibrary() {
    setLastSort(undefined);
    setVisited(new Set());
    setMode("Deploy");
    setActivation(undefined);
    navigate(all);
    setModal(undefined);
  }
  const machines = {
    machine,
    known,
    remember,
    connect,
    busy,
    problem,
    addMachine: () => setAddingMachine(true),
  };
  function manageMachines() {
    setActivation(undefined);
    setMode("Machines");
    changePage("deploy");
  }
  const error = (className?: string) =>
    problem && (
      <p role="alert" className={cn(alert, className)}>
        <Prose>{problem}</Prose>
      </p>
    );
  // A message at the top of a page rather than inside a dialog.
  const pageError = "mx-6.5 mt-0 mb-3";
  const workspace = (
    <NavigationPanel.Provider
      value={{ hidden, toggle: () => setHidden(!hidden) }}
    >
      <div
        className={cn(
          "@container/frame grid h-full grid-cols-[auto_minmax(0,1fr)_auto] grid-rows-[minmax(60px,auto)_minmax(0,1fr)] overflow-hidden",
          settings && "hidden",
        )}
      >
        {!hidden && (
          <ResizablePanel
            name="navigation"
            className="row-[1/3] w-[222px] max-w-[max(188px,26cqw)] max-[1150px]:w-[195px]"
          >
            <Sidebar
              snapshot={snapshot}
              collectionMenu={collectionMenu}
              machineMenu={
                <MachineMenu
                  {...machines}
                  dismiss={() => setProblem("")}
                  manage={manageMachines}
                />
              }
              busy={busy}
              find={() => setFinding(true)}
              open={open}
              navigate={navigate}
              page={page}
              changePage={changePage}
              view={view}
              inView={inView}
              selected={selected}
              organize={organize}
              moveCollection={moveCollection}
              pinCollection={pinCollection}
              orderCollections={orderCollections}
            />
          </ResizablePanel>
        )}
        {page === "library" && (
          <LibraryPage
            model={model}
            activity={activity.data}
            error={!modal && error(pageError)}
            manageHarnesses={() => showSettings("harnesses")}
            discover={() => changePage("discover")}
            share={(id) => {
              setServer(id);
              changePage("mcp");
            }}
          />
        )}
        {page === "mcp" && (
          <McpPage
            model={model}
            error={error(pageError)}
            add={() => open("create")}
            reveal={server}
            discover={() => changePage("discover")}
            deploy={(id) => {
              setSelected([id]);
              open("deploy");
            }}
            key={machine.alias}
            machine={machine}
            snapshot={source}
            changed={setSnapshot}
            busy={busy}
            setBusy={setBusy}
          />
        )}
        {page === "sessions" && (
          <main
            data-page="sessions"
            className="col-[2/-1] row-[1/-1] flex min-w-0 flex-col overflow-hidden"
          >
            <Sessions
              key={machine.alias}
              machine={machine}
              snapshot={source}
              notice={error(pageError)}
            />
          </main>
        )}
        {page === "memory" && (
          <main
            data-page="memory"
            className="col-[2/-1] row-[1/-1] flex min-w-0 flex-col overflow-hidden"
          >
            <Memory
              key={machine.alias}
              machine={machine}
              snapshot={source}
              changed={setSnapshot}
              busy={busy}
              setBusy={setBusy}
              restore={(id, after) =>
                void load({ action: "restore", id }, after)
              }
              notice={error(pageError)}
            />
          </main>
        )}
        <PageNotice value={!modal && error("mt-0 mb-3")}>
          {page === "usage" && (
            <main data-page="usage" className={pageClass}>
              <Usage
                key={machine.alias}
                machine={machine}
                known={known}
                harnesses={layout.visible.map((h) => h.name)}
                snapshot={snapshot}
                activity={activity}
                show={model.actions.show}
                showUnused={() => navigate("Unused")}
              />
            </main>
          )}
          {visited.has("discover") && (
            <main
              data-page="discover"
              hidden={page !== "discover"}
              className={pageClass}
            >
              <Exchange
                machine={machine}
                known={known}
                snapshot={source}
                ids={[]}
                sharing={false}
                setWorking={setBusy}
                deployments={() => showSwitch()}
                deploy={(rows, { group, folder }) => {
                  if (rows.length) setStaged(rows);
                  const harness = layout.preferred;
                  const open = { group, harness, project: folder };
                  showSwitch(rows.length ? undefined : open, group);
                }}
                setUp={(entry) => {
                  setSetup(entry);
                  open("create");
                }}
                done={(data, g, stay) => {
                  setSnapshot(checkSnapshot(data));
                  if (stay) return;
                  navigate(g ? "group:" + g : all);
                  setVisited((prev) => {
                    const next = new Set(prev);
                    next.delete("discover");
                    return next;
                  });
                }}
              />
            </main>
          )}
          {visited.has("deploy") && (
            <main
              data-page="deploy"
              hidden={page !== "deploy"}
              className={pageClass}
            >
              <Workspace
                activity={activity.data}
                manageHarnesses={() => showSettings("harnesses")}
                addProject={() => showSettings("projects")}
                start={{
                  create: () => open("new"),
                  suggest: model.inboxItems.length
                    ? () => open("suggest")
                    : undefined,
                  find: source.inventory.items.length
                    ? undefined
                    : {
                        add: () => showSettings("sources"),
                        discover: () => changePage("discover"),
                      },
                }}
                staged={staged}
                setStaged={setStaged}
                mode={mode}
                setMode={(next) => {
                  setActivation(undefined);
                  setMode(next);
                }}
                activation={activation}
                selectAssignment={setActivation}
                remember={remember}
                current={{ machine, data: source }}
                known={known}
                initial={group}
                busy={busy}
                setBusy={setBusy}
                changed={setSnapshot}
              />
            </main>
          )}
        </PageNotice>
        {modal && (
          <LibraryDialogs
            model={model}
            modal={modal}
            reveal={page === "mcp" ? setServer : undefined}
            setup={setup}
            error={error()}
          />
        )}
      </div>
    </NavigationPanel.Provider>
  );
  return (
    <>
      {workspace}
      {finding && (
        <QuickOpen
          model={model}
          navigation={navigation}
          known={known}
          connect={(next) => void connect(next)}
          close={() => setFinding(false)}
        />
      )}
      {addingMachine && (
        <AddMachineDialog
          known={known}
          switchLibrary
          close={() => setAddingMachine(false)}
          connected={(next, data) => {
            openMachine(next, data);
            showLibrary();
          }}
        />
      )}
      {settings && (
        <Settings
          {...machines}
          snapshot={source}
          start={settings}
          close={closeSettings}
          manage={manageMachines}
          clearError={() => setProblem("")}
          deploy={(rows) => {
            setStaged(rows);
            showSwitch();
          }}
          save={savePaths}
          setBusy={setBusy}
          changed={setSnapshot}
        />
      )}
    </>
  );
}
