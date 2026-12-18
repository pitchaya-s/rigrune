import {
  AlertTriangle,
  PanelRight,
  Plus,
  RefreshCw,
  Search,
  X,
} from "lucide-react";
import React from "react";
import {
  alert,
  bareInput,
  cn,
  inputBox,
  line,
  primary,
} from "../components/ui";
import { Inspector } from "../library/Inspector";
import { LibraryToolbar } from "../library/LibraryToolbar";
import { ResourceTable } from "../library/ResourceTable";
import type { LibraryWorkspace } from "./useLibraryWorkspace";

const headerButton = "text-muted hover:text-ink aria-pressed:text-ink";
const sortedButton =
  "hover:bg-[color-mix(in_srgb,var(--surface)_55%,transparent)]";
export function LibraryPage({
  model,
  error,
  manageHarnesses,
}: {
  model: LibraryWorkspace;
  error: React.ReactNode;
  manageHarnesses: () => void;
}) {
  const {
    snapshot,
    source,
    inspector,
    setInspector,
    lastSort,
    setLastSort,
    host,
    group,
    subset,
    visible,
    inboxItems,
    library: { machine, request, stale, setProblem, busy, load },
    index: { active, labels, similar },
    filters: {
      view,
      query,
      setQuery,
      kinds,
      setKinds,
      location,
      setLocation,
      filter,
      setFilter,
      displayedLocation,
    },
    selection: { item, setFocus, selected, setSelected },
    dialogs: { setValue, open },
    actions: { save, update, navigate, groupAssignments, showSwitch },
  } = model;
  const items = snapshot.inventory.items;
  const pageError = "mx-6.5 mt-0 mb-3";
  return (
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
      <main className="flex min-w-0 flex-col motion-full:animate-page-in">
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
          kinds={kinds}
          setKinds={setKinds}
          setSelected={setSelected}
          setLocation={setLocation}
          filter={filter}
          setFilter={setFilter}
          displayedLocation={displayedLocation}
        />
        {error}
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
          manageHarnesses={manageHarnesses}
          filtered={!!(query || filter || location || kinds.length)}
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
        <div
          className={
            model.narrow
              ? "fixed right-0 bottom-0 top-18 z-10 w-72 bg-surface shadow-xl [&>section]:h-full"
              : "contents"
          }
        >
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
        </div>
      )}
    </>
  );
}
