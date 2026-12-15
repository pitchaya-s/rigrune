import { Activity } from "./Activity";
import { Settings } from "../settings/Settings";
import { useLibrary } from "./useLibrary";
import { OrganizeDialogs } from "../library/OrganizeDialogs";
import { AddMachineDialog } from "./AddMachineDialog";
import { MachineMenu } from "./MachinePicker";
import { LibraryToolbar } from "../library/LibraryToolbar";
import { Inspector } from "../library/Inspector";
import { ResourceTable } from "../library/ResourceTable";
import { Sidebar } from "./Sidebar";
import { libraryView } from "../lib/harnesses";
import { useHarnesses, usePreferences } from "../settings/preferences";
import { Dialog } from "../components/Dialog";
import { type Modal, type Open, all } from "./navigation";
import { Workspace, type Mode } from "../deploy/Workspace";

import { InboxReview } from "../library/InboxReview";
import { libraryIndex } from "../library/libraryIndex";
import { matches, organizeDraft } from "../library/organization";
import { Exchange } from "../discover/Exchange";
import { useNavigation } from "./useNavigation";
import React, { useState } from "react";
import { checkSnapshot, type Machine } from "../lib/hosts";
import {
  Search,
  RefreshCw,
  Plus,
  X,
  PanelRight,
  AlertTriangle,
  Combine,
  FolderOpen,
  Palette,
  Pencil,
  Power,
  Share2,
  Trash2,
} from "lucide-react";
import { type MenuItem } from "../components/ContextMenu";
import { RuneMark } from "../components/RuneMark";
import {
  alert,
  bareInput,
  cn,
  dialogScope,
  inputBox,
  line,
  outline,
  workspaceColumns,
  workspacePage,
  primary,
} from "../components/ui";
import {
  getLabels,
  belongs,
  type Catalog,
  type Target,
  type Labels,
} from "../lib/types";

const Editor = React.lazy(() => import("../library/Editor"));
const headerButton = "text-muted hover:text-ink aria-pressed:text-ink";
const sortedButton =
  "hover:bg-[color-mix(in_srgb,var(--surface)_55%,transparent)]";
// Discover and Deploy scroll as whole pages beside the sidebar.
const pageClass = cn(workspacePage, "col-[2/-1] row-[1/-1]");
export function App() {
  const {
    inspector: [inspector, setInspector],
  } = usePreferences();
  const {
    machine,
    known,
    remember,
    request,
    snapshot: source,
    setSnapshot,
    stale,
    problem,
    setProblem,
    busy,
    setBusy,
    load,
    openMachine,
    switchMachine,
  } = useLibrary();
  const layout = useHarnesses(source?.harnesses ?? []);
  const snapshot = React.useMemo(
    () => source && libraryView(source, layout),
    [source, layout],
  );
  const {
    page,
    changePage,
    visited,
    setVisited,
    settings,
    showSettings,
    closeSettings,
  } = useNavigation({ busy, ready: !!snapshot, load, setProblem });
  const [view, setView] = useState(all);
  const [query, setQuery] = useState("");
  const [kind, setKind] = useState("All");
  const [focus, setFocus] = useState("");
  const [selected, setSelected] = useState<string[]>([]);
  const [modal, setModal] = useState<Modal>();
  const [value, setValue] = useState("");
  const [locked, setLocked] = useState(false);
  const [lastSort, setLastSort] = useState<{
    catalog: Catalog;
    count: number;
    version: number;
  }>();
  const [addingMachine, setAddingMachine] = useState(false);
  const [mode, setMode] = useState<Mode>("Deploy");
  const [activation, setActivation] = useState<Target>();
  const [location, setLocation] = useState("");
  const [filter, setFilter] = useState("");

  const index = React.useMemo(
    () => snapshot && libraryIndex(snapshot),
    [snapshot],
  );
  React.useEffect(() => {
    if (filter && !layout.enabled(filter)) setFilter("");
    if (activation && !layout.enabled(activation.harness))
      setActivation(undefined);
    if (selected.length && snapshot) {
      const available = new Set(snapshot.inventory.items.map((r) => r.id));
      setSelected((ids) => ids.filter((id) => available.has(id)));
    }
  }, [layout]);
  if (!snapshot || !source)
    return (
      <div
        className="flex h-screen flex-wrap items-center justify-center gap-3 text-muted"
        aria-busy={!problem}
      >
        <RuneMark />
        {problem ? (
          <>
            <p
              role="alert"
              className={cn(alert, "max-w-[520px] basis-full text-center")}
            >
              {problem}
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
    catalog: c,
    inventory: { items },
    assignments,
  } = snapshot;
  const host = machine.alias || "This computer";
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
  const { active, labels, similar, inView } = index!;
  const group = view.startsWith("group:") ? view.slice(6) : "";
  const subset = items.filter((r) => inView(r, view));
  const displayedLocation =
    location ||
    (view.startsWith("saved:") && c.filters[view.slice(6)]?.location) ||
    "";
  const visible = subset.filter((r) =>
    matches(r, labels(r.id), {
      query,
      kind,
      reader: filter,
      location: displayedLocation,
    }),
  );
  const inboxItems =
    view === "Inbox"
      ? visible.filter(
          (r) =>
            (!selected.length || selected.includes(r.id)) &&
            (r.kind === "Skill" || r.kind === "MCP"),
        )
      : [];
  const item = visible.find((r) => r.id === focus) ?? visible[0];
  const save = (edit: (d: Catalog) => void, after?: () => void) => {
    const catalog = structuredClone(c);
    edit(catalog);
    void load({ action: "save", version: snapshot.version, catalog }, after);
  };
  function savePaths(edit: (catalog: Catalog) => void, after?: () => void) {
    let removedScope = false;
    save(
      (d) => {
        edit(d);
        removedScope =
          c.projects.includes(location) && !d.projects.includes(location);
      },
      () => {
        setSelected([]);
        if (removedScope) {
          setLocation("");
          setFilter("");
        }
        after?.();
      },
    );
  }
  const update = (
    ids: string[],
    edit: (l: Labels) => void,
    after?: () => void,
  ) =>
    save((d) => {
      for (const id of ids) {
        const l = getLabels(d, id);
        edit(l);
        d.labels[id] = l;
      }
    }, after);
  const navigate = (v: string) => {
    changePage("library");
    setView(v);
    setKind("All");
    setSelected([]);
    setQuery("");
    setFocus("");
    setFilter("");
    setLocation("");
  };
  const open: Open = (m) => {
    if (m === "settings" || m === "add")
      return showSettings(m === "add" ? "sources" : "appearance");
    setValue("");
    setProblem("");
    setModal(m);
  };
  const close = () => {
    if (locked) {
      setProblem("Save or discard the current draft before closing.");
      return;
    }
    if (!busy) {
      setModal(undefined);
      setProblem("");
    }
  };
  const organize = (ids: string[], g: string) =>
    update(
      ids,
      (l) => {
        if (!l.groups.includes(g)) l.groups.push(g);
      },
      () => {
        setSelected([]);
        setModal(undefined);
      },
    );
  const groupAssignments = assignments.filter((a) => a.target.group === group);
  const showSwitch = (target?: Target) => {
    setActivation(target);
    setMode("Deploy");
    changePage("deploy");
  };
  const collectionMenu = (g: string): MenuItem[] => {
    const go = (m: Modal) => () => {
      navigate("group:" + g);
      open(m);
      if (m === "rename") setValue(g);
    };
    return [
      {
        label: "Open",
        icon: <FolderOpen />,
        onSelect: () => navigate("group:" + g),
      },
      "separator",
      {
        label: "Folder color…",
        icon: <Palette />,
        onSelect: go("folderColor"),
      },
      { label: "Rename…", icon: <Pencil />, onSelect: go("rename") },
      { label: "Compose…", icon: <Combine />, onSelect: go("composition") },
      { label: "Share…", icon: <Share2 />, onSelect: go("share") },
      {
        label: "Manage activation",
        icon: <Power />,
        onSelect: () =>
          showSwitch(
            assignments.find((a) => a.target.group === g)?.target ?? {
              group: g,
              harness: layout.preferred,
              project: null,
            },
          ),
      },
      "separator",
      {
        label: "Delete…",
        icon: <Trash2 />,
        danger: true,
        onSelect: go("remove"),
      },
    ];
  };
  const error = (className?: string) =>
    problem && (
      <p role="alert" className={cn(alert, className)}>
        {problem}
      </p>
    );
  // A message at the top of a page rather than inside a dialog.
  const pageError = "mx-6.5 mt-0 mb-3";
  const wide = page !== "library" || !inspector;
  const ids = selected.length ? selected : item ? [item.id] : [];
  const workspace = (
    <div
      className={cn(
        "grid h-screen grid-rows-[72px_minmax(0,1fr)] overflow-hidden",
        wide
          ? workspaceColumns
          : "grid-cols-[222px_minmax(0,1fr)_clamp(264px,23vw,340px)] max-[1150px]:grid-cols-[195px_minmax(0,1fr)_250px]",
        settings && "hidden",
      )}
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
        open={open}
        navigate={navigate}
        page={page}
        changePage={changePage}
        view={view}
        inView={inView}
        selected={selected}
        organize={organize}
      />
      {page === "library" && (
        <>
          <header
            data-page="library"
            className="col-[2/-1] flex items-center gap-2.25 border-b border-line px-6.5"
          >
            <label className={cn(inputBox, "mr-auto w-[min(53%,530px)]")}>
              <Search />
              <input
                className={bareInput}
                type="search"
                placeholder="Search resources, tags, paths…"
                value={query}
                onChange={(e) => {
                  setQuery(e.target.value);
                  setSelected([]);
                }}
              />
              <kbd>Ctrl K</kbd>
            </label>
            <button
              className={headerButton}
              title="Rescan (F5)"
              aria-label="Rescan"
              disabled={busy}
              onClick={() => load(undefined, () => setSelected([]))}
            >
              <RefreshCw className={busy ? "animate-spin" : ""} />
            </button>
            <button
              className={headerButton}
              title={inspector ? "Hide details" : "Show details"}
              aria-label="Details panel"
              aria-pressed={inspector}
              onClick={() => setInspector(!inspector)}
            >
              <PanelRight />
            </button>
            <button className={primary} onClick={() => open("add")}>
              <Plus />
              Add folder
            </button>
          </header>
          <main className="flex min-w-0 flex-col">
            <LibraryToolbar
              snapshot={snapshot}
              group={group}
              view={view}
              subset={subset}
              inboxItems={inboxItems}
              open={open}
              save={save}
              navigate={navigate}
              setValue={setValue}
              groupAssignments={groupAssignments}
              showSwitch={showSwitch}
              kind={kind}
              setKind={setKind}
              setSelected={setSelected}
              setLocation={setLocation}
              filter={filter}
              setFilter={setFilter}
              displayedLocation={displayedLocation}
            />
            {!modal && error(pageError)}
            {lastSort && lastSort.version === snapshot.version && (
              <div
                role="status"
                className={cn(
                  line,
                  "bg-mint py-0.75 pr-4.75 pl-6.5 text-sm text-green",
                )}
              >
                <span className="mr-auto">
                  Organized {lastSort.count}{" "}
                  {lastSort.count === 1 ? "resource" : "resources"}
                </span>
                <button
                  className={sortedButton}
                  disabled={busy}
                  onClick={() =>
                    load(
                      {
                        action: "save",
                        version: lastSort.version,
                        catalog: lastSort.catalog,
                      },
                      () => {
                        setLastSort(undefined);
                        navigate("Inbox");
                      },
                    )
                  }
                >
                  Undo
                </button>
                <button
                  className={sortedButton}
                  aria-label="Dismiss"
                  onClick={() => setLastSort(undefined)}
                >
                  <X />
                </button>
              </div>
            )}
            {snapshot.history?.pending && (
              <button
                className={cn(
                  alert,
                  pageError,
                  "justify-start hover:bg-[color-mix(in_srgb,var(--warn-bg),var(--warn)_8%)]",
                )}
                onClick={() => open("history")}
              >
                <AlertTriangle />
                Interrupted operation · Review recovery
              </button>
            )}
            <ResourceTable
              snapshot={snapshot}
              selected={selected}
              setSelected={setSelected}
              open={open}
              update={update}
              visible={visible}
              labels={labels}
              active={active}
              item={item}
              inspector={inspector}
              setFocus={setFocus}
              setInspector={setInspector}
              displayedLocation={displayedLocation}
              navigate={navigate}
              view={view}
              hiddenResources={source.inventory.items.length > items.length}
              manageHarnesses={() => showSettings("harnesses")}
              filtered={!!(query || filter || location) || kind !== "All"}
            />
            <div className="flex items-center justify-between gap-2.25 border-t border-line px-6.5 py-2.5 text-xs text-muted tabular-nums">
              <span>
                {visible.length} shown
                {selected.length ? " · " + selected.length + " selected" : ""}
              </span>
              <span>
                {busy
                  ? "Reading library…"
                  : stale
                    ? "Last result · refresh to verify"
                    : host}
              </span>
            </div>
          </main>
          {inspector && (
            <Inspector
              snapshot={snapshot}
              item={item}
              setInspector={setInspector}
              open={open}
              machine={machine}
              request={request}
              setProblem={setProblem}
              labels={labels}
              setSelected={setSelected}
              navigate={navigate}
              similar={similar}
              setFocus={setFocus}
              update={update}
              active={active}
            />
          )}
        </>
      )}
      {visited.has("discover") && (
        <main
          data-page="discover"
          hidden={page !== "discover"}
          className={pageClass}
        >
          {!modal && page === "discover" && error(pageError)}
          <Exchange
            machine={machine}
            known={known}
            snapshot={source}
            ids={[]}
            collection={group}
            sharing={false}
            setWorking={setBusy}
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
          {!modal && page === "deploy" && error(pageError)}
          <Workspace
            manageHarnesses={() => showSettings("harnesses")}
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
      {modal && (
        <Dialog
          title={
            {
              share: "Share resources",
              editor: item?.name || "Editor",
              tags: "Bulk tags",
              filter: "Save a smart filter",
              folderColor: "Folder color",
              rename: "Rename collection",
              history: "History",
              new: "New collection",
              composition: "Compose collection",
              organize: "Organize resources",
              suggest: "Suggested collections",
              remove: "Delete collection?",
              issues: "Scan notices",
            }[modal]
          }
          close={close}
          className={cn(
            dialogScope,
            {
              share: "w-[min(670px,90vw)]",
              editor: "max-h-[95vh] w-[min(1024px,94vw)]",
              suggest: "max-h-[92vh] w-[min(680px,94vw)]",
              composition: "max-h-[92vh] w-[min(560px,94vw)]",
            }[modal as string],
          )}
        >
          {error()}
          {modal === "share" && (
            <Exchange
              machine={machine}
              known={known}
              snapshot={source}
              ids={selected.length ? selected : subset.map((r) => r.id)}
              collection={group}
              sharing
              done={(data, g) => {
                setSnapshot(checkSnapshot(data));
                navigate(g ? "group:" + g : all);
                setModal(undefined);
              }}
            />
          )}
          {modal === "editor" && item && (
            <React.Suspense fallback="Opening editor…">
              <Editor
                item={item}
                lock={setLocked}
                machine={machine}
                done={(next) => {
                  setSnapshot(checkSnapshot(next));
                  setModal(undefined);
                  setProblem("");
                }}
              />
            </React.Suspense>
          )}
          {modal === "suggest" && (
            <InboxReview
              catalog={c}
              items={inboxItems}
              busy={busy}
              apply={(draft, count) =>
                save(
                  (d) => organizeDraft(d, draft),
                  () => {
                    setLastSort({
                      catalog: c,
                      count,
                      version: snapshot.version + 1,
                    });
                    setSelected([]);
                    setModal(undefined);
                  },
                )
              }
            />
          )}
          <OrganizeDialogs
            key={modal}
            snapshot={snapshot}
            modal={modal}
            value={value}
            setValue={setValue}
            selected={selected}
            setSelected={setSelected}
            update={update}
            save={save}
            setModal={setModal}
            filter={filter}
            kind={kind}
            location={location}
            query={query}
            setProblem={setProblem}
            navigate={navigate}
            group={group}
            ids={ids}
            organize={organize}
            open={open}
            busy={busy}
          />
          {modal === "remove" && (
            <>
              <p>
                Remove {group} and its subcollections from the catalog. Source
                files stay in place. Disable assignments first.
              </p>
              <button
                className={cn(primary, "mt-3.5")}
                onClick={() =>
                  save(
                    (d) => {
                      const keep = (g: string) => !belongs([g], group);
                      d.groups = d.groups.filter(keep);
                      if (d.folder_colors)
                        for (const key of Object.keys(d.folder_colors))
                          if (!keep(key)) delete d.folder_colors[key];
                      d.recipes = Object.fromEntries(
                        Object.entries(d.recipes)
                          .filter(([key]) => keep(key))
                          .map(([key, r]) => [
                            key,
                            { ...r, includes: r.includes.filter(keep) },
                          ]),
                      );
                      Object.values(d.labels).forEach(
                        (l) => (l.groups = l.groups.filter(keep)),
                      );
                    },
                    () => {
                      navigate(all);
                      setModal(undefined);
                    },
                  )
                }
              >
                Delete collection
              </button>
            </>
          )}
          <Activity
            snapshot={source}
            modal={modal}
            host={host}
            busy={busy}
            load={load}
            setModal={setModal}
          />
        </Dialog>
      )}
    </div>
  );
  return (
    <>
      {workspace}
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
          save={savePaths}
        />
      )}
    </>
  );
}
