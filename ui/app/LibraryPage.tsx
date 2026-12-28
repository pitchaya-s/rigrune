import { displayName } from "../lib/kinds";
import { Count } from "../components/Count";
import {
  NavigationButton,
  DetailsButton,
  ResizablePanel,
} from "../components/WorkspacePanels";
import { AlertTriangle, Plus, RefreshCw, Search, X } from "lucide-react";
import React from "react";
import {
  alert,
  bareInput,
  cn,
  inputBox,
  line,
  outline,
} from "../components/ui";
import { CollectionNameInput } from "../library/CollectionNameInput";
import { CollectionFolder } from "../components/CollectionFolder";
import type { Activity } from "../library/activity";
import { Cleanup } from "../library/Cleanup";
import { cleanable } from "../library/cleanable";
import { DetailPane } from "../library/DetailPane";
import { Inspector } from "../library/Inspector";
import {
  CollectionActions,
  LibraryAction,
  LibraryToolbar,
} from "../library/LibraryToolbar";
import { UndoNotice } from "../library/UndoNotice";
import { useDeleteResources } from "../library/useDeleteResources";
import { ResourceTable } from "../library/ResourceTable";
import { rescanKey, shortcut } from "../lib/shortcuts";
import type { LibraryWorkspace } from "./useLibraryWorkspace";

const headerButton = "text-muted hover:text-ink aria-pressed:text-ink";
const sortedButton =
  "hover:bg-[color-mix(in_srgb,var(--surface)_55%,transparent)]";
export function LibraryPage({
  model,
  error,
  manageHarnesses,
  discover,
  share,
  activity,
}: {
  activity?: Activity;
  model: LibraryWorkspace;
  error: React.ReactNode;
  manageHarnesses: () => void;
  discover: () => void;
  share: (id: string) => void;
}) {
  const {
    snapshot,
    source,
    inspector,
    editor,
    setInspector,
    lastSort,
    setLastSort,
    group,
    subset,
    visible,
    library: { machine, request, setProblem, busy, setBusy, setSnapshot, load },
    index: { active, labels, copies, similar },
    filters: {
      view,
      query,
      setQuery,
      kinds,
      locations,
      readers,
      displayedLocations,
    },
    selection: { item, focus, setFocus, selected, setSelected },
    dialogs: { open },
    actions: { update, navigate },
  } = model;
  const deletion = useDeleteResources(model);
  const sharedConfig =
    !!editor.item && !!snapshot.inventory.shared?.[editor.item.id];
  const [renaming, setRenaming] = React.useState(false);
  const [cleaning, setCleaning] = React.useState(false);
  const [cleaned, setCleaned] = React.useState<{
    review: string;
    count: number;
  }>();
  const skills = React.useMemo(
    () => (activity ? cleanable(snapshot, activity) : []),
    [snapshot, activity],
  );
  const title = group || (view.startsWith("saved:") ? view.slice(6) : view);
  const items = snapshot.inventory.items;
  const pageError = "mx-6.5 mt-0 mb-3";
  return (
    <>
      <header
        inert={!!editor.item && busy}
        data-page="library"
        className="@container col-start-2 row-start-1 min-w-0 border-b border-line px-6.5 max-[1150px]:px-3.5"
      >
        <div className="flex h-full items-center gap-2.25 @max-[880px]:gap-1.5 @max-[680px]:gap-1 [&>button]:shrink-0">
          <div className="flex min-w-0 items-center gap-[inherit]">
            <NavigationButton />
            <div className="flex min-w-0 items-center gap-2 pr-1">
              {group && (
                <button
                  className="shrink-0 p-1"
                  title="Change collection icon"
                  aria-label="Change collection icon"
                  onClick={() => open("collectionIcon")}
                >
                  <CollectionFolder
                    name={group}
                    catalog={snapshot.catalog}
                    className="size-5.5"
                  />
                </button>
              )}
              {renaming && group ? (
                <CollectionNameInput
                  className="w-[min(18ch,17cqw)] font-semibold"
                  path={group}
                  rename={model.actions.moveCollection}
                  close={() => setRenaming(false)}
                />
              ) : (
                <h1
                  title={title}
                  className="max-w-[min(26ch,21cqw)] truncate text-base font-semibold tracking-normal @max-[440px]:max-w-[30cqw]"
                >
                  {group ? (
                    <button
                      className="block w-full cursor-text truncate rounded-sm p-0 text-base font-semibold hover:underline"
                      onClick={() => setRenaming(true)}
                    >
                      {title}
                    </button>
                  ) : (
                    title
                  )}
                </h1>
              )}
              <Count
                total={subset.length}
                shown={visible.length}
                noun="resource"
              />
            </div>
            {group && <CollectionActions model={model} />}
          </div>
          <label
            className={cn(
              inputBox,
              "mr-auto w-[clamp(150px,calc(50cqw-175px),360px)] min-w-0 shrink-0 @max-[720px]:shrink @max-[440px]:w-auto @max-[440px]:flex-1 @max-[440px]:basis-20",
            )}
          >
            <Search className="@max-[610px]:hidden" />
            <input
              className={cn(bareInput, "min-w-0 flex-1 text-ellipsis")}
              aria-label="Search resources, tags, paths"
              type="search"
              placeholder="Search resources…"
              title={`Search resources, tags, paths (${shortcut("F")})`}
              value={query}
              onChange={(e) => {
                setQuery(e.target.value);
                setSelected([]);
              }}
            />
            <kbd className="@max-[1030px]:hidden">{shortcut("F")}</kbd>
          </label>
          <button
            className={headerButton}
            title={`Rescan (${rescanKey})`}
            aria-label="Rescan"
            disabled={busy}
            onClick={() => load(undefined, () => setSelected([]))}
          >
            <RefreshCw className={busy && !editor.item ? "animate-spin" : ""} />
          </button>
          {!inspector && !editor.item && (
            <DetailsButton onClick={() => setInspector(true)} />
          )}
          <LibraryAction model={model} />
          <button
            className={cn(outline, "@max-[560px]:px-2")}
            title="New skill, agent, command or MCP server"
            aria-label="New resource"
            onClick={() => open("create")}
          >
            <Plus />
            <span className="@max-[560px]:hidden">New</span>
          </button>
        </div>
      </header>
      <main
        inert={!!editor.item && busy}
        className="col-start-2 row-start-2 flex min-w-0 flex-col motion-full:animate-page-in"
      >
        <LibraryToolbar model={model} />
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
            An operation was interrupted. Review recovery
          </button>
        )}
        {view === "Unused" && activity && (subset.length || skills.length) ? (
          <div
            className={cn(line, "mx-6.5 mt-0 mb-3 gap-6 max-[1150px]:mx-3.5")}
          >
            <p className="m-0 text-sm text-muted">
              {subset.length
                ? `These load in every session and have no recorded use in the last ${activity.days} days. Select one to see which harnesses don’t use it.`
                : `Everything here was used in the last ${activity.days} days, but some skills load in harnesses that don’t use them.`}
            </p>
            {skills.length > 0 && (
              <button
                className={cn(outline, "shrink-0")}
                disabled={busy || !!snapshot.history.pending}
                onClick={() => setCleaning(true)}
              >
                Clean up skills…
              </button>
            )}
          </div>
        ) : null}
        {cleaning && activity && (
          <Cleanup
            model={model}
            activity={activity}
            skills={skills}
            close={() => setCleaning(false)}
            done={(review, count) => {
              setCleaning(false);
              setCleaned({ review, count });
            }}
          />
        )}
        {cleaned && (
          <UndoNotice
            model={model}
            review={cleaned.review}
            close={() => setCleaned(undefined)}
          >
            {cleaned.count === 1
              ? "1 skill cleaned up"
              : cleaned.count + " skills cleaned up"}
          </UndoNotice>
        )}
        {deletion.notice}
        {deletion.dialog}
        <ResourceTable
          discover={discover}
          remove={deletion.remove}
          snapshot={snapshot}
          selected={selected}
          setSelected={setSelected}
          open={open}
          update={update}
          visible={visible}
          labels={labels}
          active={active}
          copies={copies}
          item={editor.item ?? item}
          inspector={inspector || !!editor.item}
          inspect={editor.inspect}
          focus={focus}
          setFocus={setFocus}
          setInspector={(show) => {
            editor.close();
            setInspector(show);
          }}
          displayedLocations={displayedLocations}
          navigate={navigate}
          activity={activity}
          view={view}
          hiddenResources={source.inventory.items.length > items.length}
          manageHarnesses={manageHarnesses}
          filtered={
            !!(query || readers.length || locations.length || kinds.length)
          }
        />
      </main>
      {editor.item ? (
        <ResizablePanel
          name="editor"
          className={
            model.narrow
              ? "fixed inset-y-0 right-0 z-10 w-[480px] max-w-[90cqw] shadow-xl"
              : "col-start-3 row-[1/-1] w-[clamp(380px,38cqw,640px)] max-w-[42cqw]"
          }
        >
          <DetailPane
            key={editor.item.id}
            label="File editor"
            title={
              sharedConfig
                ? "Shared config of " + displayName(editor.item)
                : displayName(editor.item)
            }
            path={
              sharedConfig
                ? undefined
                : editor.item.kind === "Skill"
                  ? editor.item.path + "/SKILL.md"
                  : editor.item.path
            }
            home={snapshot.home}
            machine={machine}
            file={{ ...editor.item, config: sharedConfig }}
            busy={busy}
            setBusy={setBusy}
            changed={setSnapshot}
            close={editor.close}
            hide={() => {
              editor.close();
              setInspector(false);
            }}
            className="h-full"
          />
        </ResizablePanel>
      ) : (
        inspector && (
          <ResizablePanel
            name="details"
            className={
              model.narrow
                ? "fixed inset-y-0 right-0 z-10 w-72 max-w-[90cqw] bg-surface shadow-xl [&>section]:h-full"
                : "col-start-3 row-[1/-1] w-[clamp(264px,23cqw,340px)] max-w-[38cqw] max-[1150px]:w-[250px] [&>section]:h-full"
            }
          >
            <Inspector
              remove={deletion.remove}
              snapshot={snapshot}
              item={item}
              setInspector={setInspector}
              open={open}
              inspect={editor.inspect}
              machine={machine}
              changed={setSnapshot}
              request={request}
              setProblem={setProblem}
              labels={labels}
              setSelected={setSelected}
              navigate={navigate}
              copies={copies}
              similar={similar}
              share={share}
              setFocus={setFocus}
              update={update}
              active={active}
              activity={activity}
            />
          </ResizablePanel>
        )
      )}
    </>
  );
}
