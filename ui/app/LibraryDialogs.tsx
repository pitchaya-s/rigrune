import React from "react";
import { Dialog } from "../components/Dialog";
import { cn, dialogScope, primary } from "../components/ui";
import { Exchange } from "../discover/Exchange";
import { checkSnapshot } from "../lib/hosts";
import { belongs } from "../lib/types";
import { InboxReview } from "../library/InboxReview";
import { organizeDraft } from "../library/organization";
import { OrganizeDialogs } from "../library/OrganizeDialogs";
import { Activity } from "./Activity";
import { all, type Modal } from "./navigation";
import type { LibraryWorkspace } from "./useLibraryWorkspace";

const Editor = React.lazy(() => import("../library/Editor"));
export function LibraryDialogs({
  model,
  modal,
  error,
}: {
  model: LibraryWorkspace;
  modal: Modal;
  error: React.ReactNode;
}) {
  const {
    snapshot,
    source,
    setLastSort,
    host,
    group,
    subset,
    inboxItems,
    library: { machine, known, setSnapshot, setProblem, busy, load },
    filters: { query, kinds, location, filter },
    selection: { item, selected, setSelected, ids },
    dialogs: { setModal, value, setValue, setLocked, open, close },
    actions: { save, update, navigate, organize },
  } = model;
  const c = snapshot.catalog;
  return (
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
          share: "w-[min(670px,calc(90vw/var(--ui-scale)))]",
          editor:
            "max-h-[calc(95vh/var(--ui-scale))] w-[min(1024px,calc(94vw/var(--ui-scale)))]",
          suggest:
            "max-h-[calc(92vh/var(--ui-scale))] w-[min(680px,calc(94vw/var(--ui-scale)))]",
          composition:
            "max-h-[calc(92vh/var(--ui-scale))] w-[min(560px,calc(94vw/var(--ui-scale)))]",
        }[modal as string],
      )}
    >
      {error}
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
        kinds={kinds}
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
            Remove {group} and its subcollections from the catalog. Source files
            stay in place. Disable assignments first.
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
  );
}
