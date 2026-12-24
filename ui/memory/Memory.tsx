import { NotebookPen, RefreshCw, Search, Undo2, X } from "lucide-react";
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { Count } from "../components/Count";
import { Dialog, DialogActions } from "../components/Dialog";
import { SelectField } from "../components/FilterMenu";
import { Prose } from "../components/Prose";
import {
  alert,
  bareInput,
  cn,
  dangerous,
  empty,
  inputBox,
  line,
  outline,
} from "../components/ui";
import {
  DetailsButton,
  NavigationButton,
  ResizablePanel,
} from "../components/WorkspacePanels";
import { DetailPane } from "../library/DetailPane";
import { call, checkSnapshot, type Machine } from "../lib/hosts";
import type { Plan, Snapshot } from "../lib/types";
import { useHarnesses, usePreferences } from "../settings/preferences";
import { AddToInstructions } from "./AddToInstructions";
import { NoteActions } from "./NoteActions";
import { NoteTable } from "./NoteTable";
import {
  deleteNote,
  listNotes,
  matches,
  relist,
  typeName,
  types,
  type Host,
  type Memory as Found,
  type Row,
} from "./notes";

/** What Claude Code remembers about each project, in one list. */
export function Memory({
  machine,
  snapshot,
  changed,
  busy,
  setBusy,
  restore,
  notice,
}: {
  machine: Machine;
  snapshot: Snapshot;
  changed: (snapshot: Snapshot) => void;
  busy: boolean;
  setBusy: (busy: boolean) => void;
  /** Take back a change by its review. */
  restore: (id: string, after: () => void) => void;
  notice?: ReactNode;
}) {
  const { visible } = useHarnesses(snapshot.harnesses);
  const {
    confirmDelete: [confirm],
  } = usePreferences();
  const [found, setFound] = useState<Found>();
  const [error, setError] = useState("");
  const [query, setQuery] = useState("");
  const [project, setProject] = useState("");
  const [type, setType] = useState("");
  const [selection, select] = useState<string>();
  const [collapsed, collapse] = useState(false);
  const [adding, setAdding] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [done, setDone] = useState<{ id: string; text: string }>();
  const [revision, refresh] = useState(0);
  const reload = () => refresh((n) => n + 1);
  useEffect(() => {
    let active = true;
    call<Found>(machine, listNotes)
      .then((data) => {
        if (!active) return;
        setFound(data);
        setError("");
      })
      .catch((e) => active && setError(String(e)));
    return () => {
      active = false;
    };
  }, [machine, snapshot, revision]);
  // Claude Code writes notes while it works.
  useEffect(() => {
    addEventListener("focus", reload);
    return () => removeEventListener("focus", reload);
  }, []);

  const folders = found?.projects ?? [];
  const rows = useMemo<Row[]>(
    () =>
      (found?.projects ?? []).flatMap((folder) =>
        folder.notes.map((note) => ({ note, folder, name: note.title })),
      ),
    [found],
  );
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  const shown = rows.filter(
    (row) =>
      (!project || row.folder.path === project) &&
      (!type || row.note.type === type) &&
      matches(row, words),
  );
  const kinds = [...new Set(rows.map((row) => row.note.type ?? ""))].filter(
    Boolean,
  );
  const known = Object.keys(types);
  kinds.sort((a, b) => known.indexOf(a) - known.indexOf(b));
  const row = rows.find(({ note }) => note.file === selection);
  const index = folders.find((folder) => folder.index?.file === selection);
  const opened = row?.note ?? index?.index;
  const open = (file: string) => {
    collapse(false);
    select(file);
  };
  const clear = () => {
    setQuery("");
    setProject("");
    setType("");
  };

  async function change(payload: object, text: string) {
    setBusy(true);
    setError("");
    try {
      const { review } = await call<Plan>(machine, payload);
      const data = await call<Snapshot>(machine, { ...payload, review });
      setDone({ id: review, text });
      changed(checkSnapshot(data));
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
      setDeleting(false);
    }
  }
  const remove = (file: string) => change(deleteNote(file), "Note deleted");
  const hosts = visible
    .map(({ name }) => found?.harnesses.find((h) => h.harness === name))
    .filter((host) => !!host?.ready) as Host[];
  const long = folders.filter(
    (folder) => folder.index?.read && (!project || folder.path === project),
  );
  const strip =
    "border-b border-line px-6.5 py-1.5 text-sm max-[1150px]:px-3.5";
  return (
    <div className="@container/workspace relative flex min-h-0 flex-1">
      <div inert={busy} className="@container flex min-w-0 flex-1 flex-col">
        <div
          className={cn(
            line,
            "flex-wrap justify-start gap-2.5 px-6.5 py-3 max-[1150px]:px-3.5",
          )}
        >
          <NavigationButton />
          <h1 className="text-base font-semibold tracking-normal">Memory</h1>
          {found && (
            <Count total={rows.length} shown={shown.length} noun="note" />
          )}
          {rows.length > 0 && (
            <>
              <div
                className={cn(
                  inputBox,
                  "w-72 max-w-full min-w-32 @max-[900px]:w-48 @max-[680px]:flex-1",
                )}
              >
                <Search />
                <input
                  type="search"
                  aria-label="Search notes"
                  className={cn(bareInput, "min-w-0 flex-1")}
                  value={query}
                  placeholder="Search notes"
                  onChange={(e) => setQuery(e.target.value)}
                />
              </div>
              {/* A row of their own once space is short. */}
              <div className="contents @max-[680px]:order-last @max-[680px]:flex @max-[680px]:basis-full @max-[680px]:gap-2.5">
                {folders.length > 1 && (
                  <SelectField
                    className="w-auto max-w-45"
                    label="Project"
                    value={project}
                    options={[
                      { value: "", label: "All projects" },
                      ...folders.map(({ path, name }) => ({
                        value: path,
                        label: name,
                      })),
                    ]}
                    onChange={setProject}
                  />
                )}
                {kinds.length > 1 && (
                  <SelectField
                    className="w-auto max-w-40"
                    label="Type"
                    value={type}
                    options={[
                      { value: "", label: "All types" },
                      ...kinds.map((value) => ({
                        value,
                        label: typeName(value),
                      })),
                    ]}
                    onChange={setType}
                  />
                )}
              </div>
            </>
          )}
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
                disabled={!opened && !shown.length}
                onClick={() => open(opened?.file ?? shown[0].note.file)}
              />
            )}
          </div>
        </div>
        {notice}
        {[error, ...(found?.problems ?? [])].filter(Boolean).map((text) => (
          <p
            key={text}
            role="alert"
            className={cn(alert, "mx-6.5 mt-0 mb-3 max-[1150px]:mx-3.5")}
          >
            <Prose>{text.replaceAll(snapshot.home + "/", "~/")}</Prose>
          </p>
        ))}
        {done && snapshot.history.restore?.id === done.id && (
          <div
            role="status"
            className={cn(line, strip, "border-0 bg-mint text-green")}
          >
            <span className="mr-auto">{done.text}</span>
            <button
              className="py-1"
              disabled={busy}
              onClick={() => restore(done.id, () => setDone(undefined))}
            >
              <Undo2 />
              Undo
            </button>
            <button
              className="py-1"
              aria-label="Dismiss"
              onClick={() => setDone(undefined)}
            >
              <X />
            </button>
          </div>
        )}
        {found?.off && rows.length > 0 && (
          <p className={cn(strip, "m-0 text-muted")}>
            Memory is off in Claude Code's settings, so it doesn't use these
            notes now.
          </p>
        )}
        {long.map(({ path, name, index }) => (
          <div key={path} className={cn(line, strip, "bg-warn-bg text-warn")}>
            <span>
              The index of {name} is too long. Claude Code reads only the first{" "}
              {index!.read} of its {index!.lines} lines.
            </span>
            <button className="shrink-0 py-1" onClick={() => open(index!.file)}>
              Open index
            </button>
          </div>
        ))}
        <div className="flex-1 overflow-auto [scrollbar-width:thin]">
          {!found && !error && (
            <p className="px-6.5 text-sm text-muted">Reading notes…</p>
          )}
          {found && !rows.length && (
            <div className={cn(empty, "max-w-[430px]")}>
              <NotebookPen />
              <h2>No notes yet</h2>
              <p>
                {found.off
                  ? "Memory is off in Claude Code's settings. Turn it on there with /memory, and what it learns about your projects shows up here."
                  : "As you work, Claude Code writes down what it learns about each project: how you like things done, decisions, where to look things up. Its notes show up here."}
              </p>
            </div>
          )}
          {shown.length > 0 && (
            <NoteTable
              rows={shown}
              current={collapsed ? undefined : row?.note.file}
              open={open}
            />
          )}
          {rows.length > 0 && !shown.length && (
            <div className={empty}>
              <Search />
              <h2>No matching notes</h2>
              <p>Try other words, or show every note.</p>
              <button className={outline} onClick={clear}>
                Clear filters
              </button>
            </div>
          )}
        </div>
      </div>
      {opened && !collapsed && (
        <ResizablePanel
          name="note"
          className="w-[clamp(385px,43%,560px)] max-w-[55%] @max-[755px]/workspace:absolute @max-[755px]/workspace:inset-y-0 @max-[755px]/workspace:right-0 @max-[755px]/workspace:z-10 @max-[755px]/workspace:w-[440px] @max-[755px]/workspace:max-w-full @max-[755px]/workspace:shadow-xl"
        >
          <DetailPane
            key={opened.file}
            label="Note"
            className="h-full"
            title={row?.note.title ?? "Index of " + index!.name}
            path={opened.file}
            home={snapshot.home}
            machine={machine}
            file={{
              id: opened.file,
              path: opened.file,
              name: opened.file,
              kind: "Instructions",
              note: opened,
            }}
            changed={(data) => {
              setDone({ id: data.history.restore?.id ?? "", text: "Saved" });
              changed(data);
            }}
            saved={() => {}}
            busy={busy}
            setBusy={setBusy}
            close={() => collapse(true)}
            navigation={
              row ? (
                <NoteActions
                  note={row.note}
                  add={hosts.length ? () => setAdding(true) : undefined}
                  remove={() =>
                    confirm ? setDeleting(true) : void remove(row.note.file)
                  }
                  relist={() =>
                    void change(relist(row.note.file), "Added to the index")
                  }
                  openIndex={
                    row.folder.index
                      ? () => open(row.folder.index!.file)
                      : undefined
                  }
                />
              ) : (
                <p className="mt-0 mb-3 text-sm text-muted">
                  Claude Code reads this when it starts, up to 200 lines, and
                  opens a note when it needs one.
                </p>
              )
            }
          />
        </ResizablePanel>
      )}
      {adding && row && (
        <AddToInstructions
          row={row}
          hosts={hosts}
          station={{ machine, data: snapshot }}
          close={() => setAdding(false)}
          done={(data, id) => {
            setAdding(false);
            setDone({ id, text: `Added ${row.note.title} to instructions` });
            changed(data);
          }}
        />
      )}
      {deleting && row && (
        <Dialog
          title={`Delete ${row.note.title}?`}
          close={() => setDeleting(false)}
          busy={busy}
          className="w-[460px]"
        >
          <p className="mt-0 mb-0 text-sm">
            {row.folder.gone
              ? "This deletes the note and its line in the index."
              : `Claude Code forgets this about ${row.folder.name}. The note and its line in the index are deleted.`}{" "}
            You can undo it in History.
          </p>
          <DialogActions cancel={() => setDeleting(false)} busy={busy}>
            <button
              className={dangerous}
              disabled={busy}
              onClick={() => void remove(row.note.file)}
            >
              Delete
            </button>
          </DialogActions>
        </Dialog>
      )}
    </div>
  );
}
