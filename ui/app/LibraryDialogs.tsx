import React from "react";
import { Dialog } from "../components/Dialog";
import { cn, dialogScope, primary } from "../components/ui";
import { Exchange } from "../discover/Exchange";
import { checkSnapshot } from "../lib/hosts";
import { belongs } from "../lib/types";
import { CreateDialog } from "../library/CreateDialog";
import { DeployDialog } from "../library/DeployDialog";
import { InboxReview } from "../library/InboxReview";
import { organizeDraft } from "../library/organization";
import { OrganizeDialogs } from "../library/OrganizeDialogs";
import { Activity } from "./Activity";
import { all, type Modal } from "./navigation";
import type { LibraryWorkspace } from "./useLibraryWorkspace";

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
    filters: { query, kinds, locations, readers },
    selection: { selected, setSelected, ids },
    dialogs: { setModal, value, setValue, open, close },
    actions: { save, update, navigate, organize, moveCollection },
  } = model;
  const c = snapshot.catalog;
  return (
    <Dialog
      title={
        {
          share: "Share resources",
          tags: "Bulk tags",
          filter: "Save a smart filter",
          collectionIcon: "Choose collection icon",
          rename: "Rename collection",
          history: "History",
          new: "New collection",
          create: "New resource",
          composition: "Compose collection",
          organize: "Organize resources",
          suggest: "Suggested collections",
          remove: "Delete collection?",
          deploy: "Deploy",
          issues: "Scan notices",
        }[modal]
      }
      close={close}
      className={cn(
        dialogScope,
        {
          collectionIcon: "w-[420px]",
          share: "w-[min(670px,calc(90vw/var(--ui-scale)))]",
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
      {modal === "suggest" && (
        <InboxReview
          catalog={c}
          items={inboxItems}
          home={snapshot.home}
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
      {modal === "create" && <CreateDialog model={model} />}
      {modal === "deploy" && <DeployDialog model={model} />}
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
        readers={readers}
        kinds={kinds}
        locations={locations}
        query={query}
        setProblem={setProblem}
        navigate={navigate}
        group={group}
        ids={ids}
        organize={organize}
        moveCollection={moveCollection}
        open={open}
        busy={busy}
        suggestions={inboxItems.length}
      />
      {modal === "remove" && (
        <>
          <p>
            Removes {group} and any collections inside it. Your files stay where
            they are. Remove its deployments first.
          </p>
          <button
            className={cn(primary, "mt-3.5")}
            onClick={() =>
              save(
                (d) => {
                  const keep = (g: string) => !belongs([g], group);
                  d.groups = d.groups.filter(keep);
                  for (const map of [d.folder_colors, d.folder_icons])
                    if (map)
                      for (const key of Object.keys(map))
                        if (!keep(key)) delete map[key];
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
