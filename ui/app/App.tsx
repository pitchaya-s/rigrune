import type { Entry } from "../discover/catalog";
import { PaneSlot } from "../components/Pane";
import { Prose } from "../components/Prose";
import {
  NavigationPanel,
  PageNotice,
  ResizablePanel,
} from "../components/WorkspacePanels";
import { RefreshCw } from "lucide-react";
import { memo, useEffect, useState, type ReactNode } from "react";
import { RuneMark } from "../components/RuneMark";
import { alert, cn, outline, sidebar, workspacePage } from "../components/ui";
import { Workspace, type Mode } from "../deploy/Workspace";
import type { Row } from "../deploy/stations";
import { Exchange } from "../discover/Exchange";
import { checkSnapshot, type Machine } from "../lib/hosts";
import { type Target } from "../lib/types";
import { useHarnesses, usePreferences } from "../settings/preferences";
import { Settings } from "../settings/Settings";
import { McpPage } from "./McpPage";
import { SessionsPage } from "./SessionsPage";
import { SyncPage } from "../sync/SyncPage";
import { Usage, type UsagePlace } from "../usage/Usage";
import { AddMachineDialog } from "./AddMachineDialog";
import { LibraryDialogs } from "./LibraryDialogs";
import { LibraryPage } from "./LibraryPage";
import { MachineMenu } from "./MachinePicker";
import { all, areaOf, type Page } from "./navigation";
import { QuickOpen } from "./QuickOpen";
import { Rail } from "./Rail";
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
/** A page that keeps its place while another one is open. Until it shows
 * again, it doesn't follow what happens there. */
const KeptPage = memo(
  function KeptPage({
    name,
    shown,
    children,
  }: {
    name: Page;
    shown: boolean;
    children: ReactNode;
  }) {
    return (
      <main data-page={name} hidden={!shown} className={pageClass}>
        {children}
      </main>
    );
  },
  (before, next) => !before.shown && !next.shown,
);

export function App() {
  const library = useLibrary();
  const [hidden, setHidden] = useState(false);
  // Where the open page puts its part of the sidebar.
  const [pane, setPane] = useState<HTMLElement | null>(null);
  const {
    machine,
    known,
    remember,
    snapshot: source,
    setSnapshot,
    problem,
    setProblem,
    busy,
    working,
    setBusy,
    load,
    openMachine,
    switchMachine,
    refresh,
  } = library;
  const layout = useHarnesses(source?.harnesses ?? []);
  // A change that already shows doesn't keep anyone on a page.
  const navigation = useNavigation({
    busy: working,
    ready: !!source,
    load,
    setProblem,
  });
  const {
    page,
    changePage,
    openArea,
    visited,
    setVisited,
    settings,
    showSettings,
    finding,
    setFinding,
  } = navigation;
  const [addingMachine, setAddingMachine] = useState(false);
  const [mode, setMode] = useState<Mode>("Deploy");
  const [usage, setUsage] = useState<UsagePlace>("Overview");
  // Deployments chosen elsewhere, to review on the Deploy tab.
  const [staged, setStaged] = useState<Row[]>();
  // What to search Discover for or open there, asked on another page.
  const [search, setSearch] = useState<{ query: string; entry?: Entry }>();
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
  const settled =
    page !== "deploy" && page !== "sync" && !settings && !model?.editor.item;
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
    index: { inView, sizes },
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
  function showLibrary() {
    setLastSort(undefined);
    setVisited(new Set());
    setMode("Deploy");
    setActivation(undefined);
    navigate(all);
    setModal(undefined);
  }
  async function connect(next: Machine) {
    if (!(await switchMachine(next))) return false;
    showLibrary();
    return true;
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
  const area = settings ? "settings" : areaOf(page);
  /** The sidebar belongs to the page that is open. */
  const slot = (open: boolean) => (open && !settings ? pane : null);
  const workspace = (
    <NavigationPanel.Provider
      value={{ hidden, toggle: () => setHidden(!hidden) }}
    >
      <div className="relative flex h-full overflow-hidden">
        <Rail
          snapshot={snapshot}
          area={area}
          go={(next) => {
            if (next === area) setHidden(false);
            else openArea(next);
          }}
          find={() => setFinding(true)}
          open={open}
          busy={busy}
          machineMenu={
            <MachineMenu
              {...machines}
              dismiss={() => setProblem("")}
              manage={manageMachines}
            />
          }
        />
        <div className="@container/frame grid min-w-0 flex-1 grid-cols-[auto_minmax(0,1fr)_auto] grid-rows-[minmax(0,1fr)]">
          {!hidden && (
            <ResizablePanel
              name="navigation"
              className="w-[236px] max-w-[max(188px,28cqw)] max-[1150px]:w-[204px]"
            >
              <aside ref={setPane} inert={working} className={sidebar} />
            </ResizablePanel>
          )}
          <div className={settings ? "hidden" : "contents"}>
            <PaneSlot value={slot(area === "library")}>
              {area === "library" && (
                <Sidebar
                  snapshot={snapshot}
                  collectionMenu={collectionMenu}
                  open={open}
                  navigate={navigate}
                  page={page}
                  changePage={changePage}
                  view={view}
                  inView={inView}
                  sizes={sizes}
                  selected={selected}
                  organize={organize}
                  moveCollection={moveCollection}
                  pinCollection={pinCollection}
                  orderCollections={orderCollections}
                />
              )}
            </PaneSlot>
            {page === "library" && (
              <LibraryPage
                model={model}
                activity={model.activity}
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
                show={setServer}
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
            {(page === "sessions" || page === "memory") && (
              <PageNotice value={error(pageError)}>
                <PaneSlot value={slot(true)}>
                  <SessionsPage
                    key={machine.alias}
                    page={page}
                    changePage={changePage}
                    machine={machine}
                    snapshot={source}
                    changed={setSnapshot}
                    busy={busy}
                    setBusy={setBusy}
                    restore={(id, after) =>
                      void load({ action: "restore", id }, after)
                    }
                  />
                </PaneSlot>
              </PageNotice>
            )}
            <PageNotice value={!modal && error("mt-0 mb-3")}>
              {page === "usage" && (
                <PaneSlot value={slot(true)}>
                  <main data-page="usage" className={pageClass}>
                    <Usage
                      key={machine.alias}
                      place={usage}
                      go={setUsage}
                      machine={machine}
                      known={known}
                      harnesses={layout.visible.map((h) => h.name)}
                      snapshot={snapshot}
                      activity={{ ...activity, data: model.activity }}
                      show={model.actions.show}
                      showUnused={() => navigate("Unused")}
                    />
                  </main>
                </PaneSlot>
              )}
              {visited.has("sync") && (
                <KeptPage name="sync" shown={page === "sync"}>
                  <SyncPage
                    key={machine.alias}
                    station={{ machine, data: source }}
                    shown={page === "sync"}
                    enabled={layout.enabled}
                    busy={busy}
                    setBusy={setBusy}
                    changed={({ data }) => setSnapshot(data)}
                    deploy={(rows) => {
                      setStaged(rows);
                      showSwitch();
                    }}
                    configure={() => {
                      showSwitch();
                      setMode("Config");
                    }}
                  />
                </KeptPage>
              )}
              {visited.has("discover") && (
                <PaneSlot value={slot(page === "discover")}>
                  <KeptPage name="discover" shown={page === "discover"}>
                    <Exchange
                      machine={machine}
                      known={known}
                      snapshot={source}
                      ids={[]}
                      sharing={false}
                      search={search}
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
                  </KeptPage>
                </PaneSlot>
              )}
              {visited.has("deploy") && (
                <PaneSlot value={slot(page === "deploy")}>
                  <KeptPage name="deploy" shown={page === "deploy"}>
                    <Workspace
                      activity={activity.data}
                      manageHarnesses={() => showSettings("harnesses")}
                      addProject={() => showSettings("projects")}
                      start={{
                        create: () => open("new"),
                        suggest: model.inboxItems.length
                          ? () => open("suggest")
                          : undefined,
                        // Every harness has settings of its own.
                        find: source.inventory.items.some(
                          (item) => item.kind !== "Settings",
                        )
                          ? undefined
                          : {
                              add: () => showSettings("sources"),
                              discover: () => changePage("discover"),
                            },
                      }}
                      find={(query, entry) => {
                        setSearch({ query, entry });
                        changePage("discover");
                      }}
                      openCollection={(name) =>
                        model.actions.navigate("group:" + name)
                      }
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
                  </KeptPage>
                </PaneSlot>
              )}
            </PageNotice>
          </div>
          {settings && (
            <PaneSlot value={pane}>
              <Settings
                {...machines}
                snapshot={source}
                start={settings}
                manage={manageMachines}
                clearError={() => setProblem("")}
                deploy={(rows) => {
                  setStaged(rows);
                  showSwitch();
                }}
                save={savePaths}
                working={working}
                setBusy={setBusy}
                changed={setSnapshot}
              />
            </PaneSlot>
          )}
        </div>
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
          openMode={(next) => {
            setActivation(undefined);
            setMode(next);
            changePage("deploy");
          }}
          openUsage={(place) => {
            setUsage(place);
            changePage("usage");
          }}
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
    </>
  );
}
