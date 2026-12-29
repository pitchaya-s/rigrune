import { displayName } from "../lib/kinds";
import { Count } from "../components/Count";
import {
  DetailsButton,
  PageHeader,
  ResizablePanel,
} from "../components/WorkspacePanels";
import { AlertTriangle, Plus, RefreshCw, X } from "lucide-react";
import React from "react";
import {
  alert,
  cn,
  headerButton,
  headerText,
  line,
  listPage,
  outline,
  primary,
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
  DeployCollection,
  LibraryToolbar,
} from "../library/LibraryToolbar";
import { UndoNotice } from "../library/UndoNotice";
import { useCopyToLibrary } from "../library/useCopyToLibrary";
import { useDeleteResources } from "../library/useDeleteResources";
import { ResourceTable } from "../library/ResourceTable";
import { folderOf, leafOf } from "../lib/collections";
import { rescanKey } from "../lib/shortcuts";
import type { LibraryWorkspace } from "./useLibraryWorkspace";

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
    filters: { view, query, kinds, locations, readers, displayedLocations },
    selection: { item, focus, setFocus, selected, setSelected },
    dialogs: { open },
    actions: { update, navigate },
  } = model;
  const deletion = useDeleteResources(model);
  const { copying, notice: copied } = useCopyToLibrary(model, setFocus);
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
  const pageError = "mx-6.5 mt-0 mb-3 max-[1150px]:mx-4";
  const folder = group && folderOf(group);
  return (
    <>
      <main
        data-page="library"
        inert={!!editor.item && busy}
        className={cn(listPage, "col-start-2 col-end-3")}
      >
        <PageHeader
          icon={
            group && (
              <button
                className="-ml-1 shrink-0 p-1"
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
            )
          }
          title={
            renaming && group ? (
              <CollectionNameInput
                className="w-[min(30ch,30cqw)] text-base font-semibold"
                path={group}
                rename={model.actions.moveCollection}
                close={() => setRenaming(false)}
              />
            ) : group ? (
              <>
                {folder && (
                  <>
                    <button
                      className="max-w-[24ch] min-w-0 shrink truncate rounded-sm p-0 text-xl font-medium text-muted hover:bg-transparent hover:text-ink"
                      title={"Open " + folder}
                      onClick={() => navigate("group:" + folder)}
                    >
                      {folder}
                    </button>
                    <span className="mx-1.5 font-normal text-muted">/</span>
                  </>
                )}
                <button
                  className="block min-w-0 shrink-[0.2] cursor-text truncate rounded-sm p-0 text-xl font-semibold hover:bg-transparent hover:underline hover:decoration-line"
                  title="Rename"
                  aria-label={group}
                  onClick={() => setRenaming(true)}
                >
                  {leafOf(group)}
                </button>
              </>
            ) : (
              title
            )
          }
          beside={
            <>
              <Count
                total={subset.length}
                shown={visible.length}
                noun="resource"
              />
              {group && <CollectionActions model={model} />}
            </>
          }
        >
          <button
            className={headerButton}
            title={`Rescan (${rescanKey})`}
            aria-label="Rescan"
            disabled={busy}
            onClick={() => load(undefined, () => setSelected([]))}
          >
            <RefreshCw className={busy && !editor.item ? "animate-spin" : ""} />
          </button>
          {group && <DeployCollection model={model} />}
          <button
            className={primary}
            title="New skill, agent, command or MCP server"
            aria-label="New resource"
            onClick={() => open("create")}
          >
            <Plus />
            <span className={headerText}>New</span>
          </button>
          {!inspector && !editor.item && (
            <DetailsButton onClick={() => setInspector(true)} />
          )}
        </PageHeader>
        <LibraryToolbar model={model} />
        {error}
        {lastSort && lastSort.version === snapshot.version && (
          <div
            role="status"
            className={cn(
              line,
              "bg-mint py-0.75 pr-4.75 pl-6.5 text-sm text-green max-[1150px]:pl-4",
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
          <div className={cn(line, "mx-6.5 mt-0 mb-3 gap-6 max-[1150px]:mx-4")}>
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
        {copied}
        {deletion.dialog}
        <ResourceTable
          discover={discover}
          remove={deletion.remove}
          copying={copying}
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
              copying={copying}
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
