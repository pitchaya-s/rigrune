import React from "react";
import { Dialog, DialogActions } from "../components/Dialog";
import { cn, dangerous, dialogScope } from "../components/ui";
import { Exchange } from "../discover/Exchange";
import { serverName, type Entry } from "../discover/catalog";
import { checkSnapshot } from "../lib/hosts";
import { leafOf } from "../lib/collections";
import { displayName } from "../lib/kinds";
import { belongs } from "../lib/types";
import { CreateDialog } from "../library/CreateDialog";
import { DeployDialog } from "../library/DeployDialog";
import { MoveToFolder, NewFolder } from "../library/FolderDialogs";
import { InboxReview } from "../library/InboxReview";
import { organizeDraft } from "../library/organization";
import { OrganizeDialogs } from "../library/OrganizeDialogs";
import { SaveToProject } from "../library/SaveToProject";
import { SkillTest } from "../library/SkillTest";
import { Activity } from "./Activity";
import { Notices } from "./Notices";
import { all, type Modal } from "./navigation";
import type { LibraryWorkspace } from "./useLibraryWorkspace";

export function LibraryDialogs({
  model,
  modal,
  reveal,
  setup,
  error,
}: {
  model: LibraryWorkspace;
  modal: Modal;
  /** Set on the MCP servers page, where a new server shows up. */
  reveal?: (id: string) => void;
  /** A server from Discover to set up. */
  setup?: Entry;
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
    actions: { save, update, navigate, organize, moveCollection, putInFolder },
  } = model;
  const c = snapshot.catalog;
  const inside = c.groups.filter((g) => g !== group && belongs([g], group));
  const deployed = source.assignments.some((a) =>
    belongs([a.target.group], group),
  );
  const shared = selected.length ? selected : subset.map((r) => r.id);
  const what = (list: string[]) => {
    const only =
      list.length === 1 &&
      snapshot.inventory.items.find((r) => r.id === list[0]);
    return only ? displayName(only) : list.length + " resources";
  };
  return (
    <Dialog
      title={
        {
          share: "Share " + what(shared),
          tags: "Tag " + what(selected),
          filter: "Save filter",
          collectionIcon: "Choose collection icon",
          rename: "Rename collection",
          history: "History",
          new: "New collection",
          folder: "New folder",
          move: "Move " + leafOf(group) + " to a folder",
          create: setup ? "Set up " + serverName(setup) : "New resource",
          composition: "Compose " + group,
          organize: "Organize " + what(ids),
          suggest: "Suggested collections",
          remove: "Delete " + group + "?",
          deploy: "Deploy " + what(ids),
          issues: "Scan notices",
          test: "Test " + what(ids),
          project: "Save " + group + " to a project",
        }[modal]
      }
      close={close}
      className={cn(
        dialogScope,
        {
          collectionIcon: "w-[420px]",
          test: "w-[min(680px,calc(94vw/var(--ui-scale)))]",
          project:
            "max-h-[calc(92vh/var(--ui-scale))] w-[min(720px,calc(94vw/var(--ui-scale)))]",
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
          ids={shared}
          collection={group}
          sharing
          close={close}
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
          close={close}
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
      {modal === "create" && (
        <CreateDialog
          model={model}
          initial={
            setup || reveal || (kinds.length === 1 && kinds[0] === "MCP")
              ? "MCP"
              : "Skill"
          }
          reveal={reveal}
          setup={setup}
        />
      )}
      {modal === "deploy" && <DeployDialog model={model} />}
      {modal === "test" && ids[0] && (
        <SkillTest machine={machine} id={ids[0]} close={close} />
      )}
      {modal === "project" && <SaveToProject model={model} />}
      {modal === "folder" && (
        <NewFolder catalog={c} busy={busy} close={close} move={putInFolder} />
      )}
      {modal === "move" && (
        <MoveToFolder
          catalog={c}
          group={group}
          busy={busy}
          close={close}
          move={putInFolder}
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
            {deployed
              ? "It is deployed. Remove its deployments before you delete it."
              : (inside.length
                  ? "This also deletes the collections inside it. "
                  : "") + "Your files stay where they are."}
          </p>
          <DialogActions cancel={() => setModal(undefined)} busy={busy}>
            <button
              className={dangerous}
              disabled={busy || deployed}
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
          </DialogActions>
        </>
      )}
      {modal === "issues" && (
        <Notices snapshot={source} busy={busy} save={save} />
      )}
      {modal === "history" && (
        <Activity
          snapshot={source}
          host={host}
          busy={busy}
          load={load}
          setModal={setModal}
        />
      )}
    </Dialog>
  );
}
