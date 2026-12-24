import {
  Bookmark,
  ChevronDown,
  Pencil,
  Plus,
  Save,
  Trash2,
} from "lucide-react";
import { useState } from "react";
import { ContextMenu, type MenuItem } from "../components/ContextMenu";
import { Dialog, DialogActions } from "../components/Dialog";
import {
  alert,
  cn,
  danger,
  dangerous,
  outline,
  primary,
} from "../components/ui";
import { call, checkSnapshot, inSentence } from "../lib/hosts";
import type { Profile, Snapshot } from "../lib/types";
import type { Row, Station } from "./stations";

const list = new Intl.ListFormat("en");
const some = (names: Iterable<string>) => {
  const all = [...new Set(names)];
  return list.format(
    all.length > 4 ? [...all.slice(0, 3), `${all.length - 3} more`] : all,
  );
};
function contents({ deployments }: Profile) {
  return deployments.length
    ? `${some(deployments.map((d) => d.group))} in ${some(deployments.map((d) => d.harness))}`
    : "Nothing deployed";
}

type Editing = {
  kind: "save" | "manage";
  name: string;
  from?: string;
  deleting?: string;
};

/** Switches between saved sets of deployments in Home. */
export function Profiles({
  station,
  named,
  switchTo,
  changed,
  setBusy,
}: {
  station: Station;
  /** Whether to say which machine this is about. */
  named: boolean;
  /** Opens the review. */
  switchTo: (profile: Profile, rows: Row[]) => void;
  changed: (station: Station) => void;
  setBusy: (busy: boolean) => void;
}) {
  const [menu, setMenu] = useState<{ x: number; y: number; end: true }>();
  const [editing, setEditing] = useState<Editing>();
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const { machine, data } = station;
  const { profiles } = data;
  const deployed = data.assignments.some((a) => a.target.project === null);
  // Before anything is deployed there is nothing to switch or save.
  if (!profiles || (!profiles.length && !deployed)) return null;
  const active = profiles.find((p) => p.current || p.changed);

  async function send(request: object, done: () => void) {
    setBusy(true);
    setSaving(true);
    setError("");
    try {
      const data = checkSnapshot(
        await call<Snapshot>(machine, { action: "profile", ...request }),
      );
      changed({ machine, data });
      done();
    } catch (e) {
      setError(String(e));
    } finally {
      setSaving(false);
      setBusy(false);
    }
  }
  function edit(next?: Editing) {
    setError("");
    setEditing(next);
  }
  const save = (name: string) =>
    send({ operation: "save", name }, () => edit());

  const items: MenuItem[] = [];
  if (profiles.length)
    items.push(
      { heading: named ? "Switch " + inSentence(machine.alias) : "Switch to" },
      ...profiles.map((profile): MenuItem => ({
        label: profile.name + (profile.changed ? " as it was saved" : ""),
        checked: profile.current,
        disabled: !profile.current && !profile.rows.length,
        onSelect: () => {
          if (!profile.current)
            switchTo(
              profile,
              profile.rows.map((row) => ({ ...row, station })),
            );
        },
      })),
      "separator",
    );
  if (active?.changed)
    items.push({
      label: "Save changes to " + active.name,
      icon: <Save />,
      onSelect: () => {
        edit({ kind: "save", name: active.name, from: active.name });
      },
    });
  items.push({
    label: "Save as new profile…",
    icon: <Plus />,
    onSelect: () => edit({ kind: "save", name: "" }),
  });
  if (profiles.length)
    items.push({
      label: "Rename or delete…",
      icon: <Pencil />,
      onSelect: () => edit({ kind: "manage", name: "" }),
    });

  const name = editing?.name.trim() ?? "";
  const taken = profiles.find(
    (p) => p.name.toLowerCase() === name.toLowerCase(),
  );
  return (
    <>
      <button
        className={cn(outline, "max-w-60 min-w-0")}
        aria-haspopup="menu"
        aria-expanded={!!menu}
        title="Switch between sets of deployments in Home"
        onClick={(e) => {
          const r = e.currentTarget.getBoundingClientRect();
          e.currentTarget.focus();
          setMenu(
            menu ? undefined : { x: r.right, y: r.bottom + 6, end: true },
          );
        }}
      >
        <Bookmark />
        <span className="min-w-0 truncate">
          {active ? active.name : "Profiles"}
        </span>
        {active?.changed && (
          <span className="font-normal text-muted">changed</span>
        )}
        <ChevronDown className="text-muted" />
      </button>
      {menu && (
        <ContextMenu
          label="Profiles"
          at={menu}
          items={items}
          onClose={() => setMenu(undefined)}
        />
      )}
      {editing?.kind === "save" && (
        <Dialog
          title={editing.from ? "Save changes" : "Save profile"}
          busy={saving}
          close={() => edit()}
        >
          <form
            onSubmit={(e) => {
              e.preventDefault();
              if (name) void save(name);
            }}
          >
            {editing.from ? (
              <p>
                <strong>{editing.from}</strong> will hold what is deployed in
                Home now, instead of what it had.
              </p>
            ) : (
              <>
                <label className="block font-medium">
                  Name
                  <input
                    autoFocus
                    required
                    maxLength={60}
                    className="mt-1.5"
                    placeholder="Frontend"
                    value={editing.name}
                    disabled={saving}
                    onChange={(e) => {
                      setError("");
                      setEditing({ ...editing, name: e.target.value });
                    }}
                  />
                </label>
                <p className="mt-2 mb-0 text-sm leading-relaxed text-muted">
                  {taken
                    ? `${taken.name} exists already. This replaces what it has.`
                    : "Remembers which collections are deployed in Home, and to which harnesses. Projects aren't part of it."}
                </p>
              </>
            )}
            {error && (
              <p role="alert" className={alert}>
                {error}
              </p>
            )}
            <DialogActions cancel={() => edit()} busy={saving}>
              <button className={primary} disabled={saving || !name}>
                {taken && !editing.from ? "Replace" : "Save"}
              </button>
            </DialogActions>
          </form>
        </Dialog>
      )}
      {editing?.kind === "manage" && (
        <Dialog title="Profiles" busy={saving} close={() => edit()}>
          <ul className="m-0 grid list-none gap-1 p-0">
            {profiles.map((profile) => (
              <li
                key={profile.name}
                className="flex min-h-12 items-center gap-2 border-b border-line py-1.5 last:border-0"
              >
                {editing.from === profile.name ? (
                  <form
                    className="flex min-w-0 flex-1 items-center gap-2"
                    onSubmit={(e) => {
                      e.preventDefault();
                      void send(
                        { operation: "rename", from: profile.name, to: name },
                        () => edit({ kind: "manage", name: "" }),
                      );
                    }}
                  >
                    <input
                      autoFocus
                      required
                      maxLength={60}
                      aria-label={"New name for " + profile.name}
                      value={editing.name}
                      disabled={saving}
                      onChange={(e) => {
                        setError("");
                        setEditing({ ...editing, name: e.target.value });
                      }}
                    />
                    <button className={primary} disabled={saving || !name}>
                      Rename
                    </button>
                  </form>
                ) : editing.deleting === profile.name ? (
                  <>
                    <span className="min-w-0 flex-1 font-medium">
                      Delete {profile.name}?
                    </span>
                    <button
                      autoFocus
                      className={outline}
                      disabled={saving}
                      onClick={() => edit({ kind: "manage", name: "" })}
                    >
                      Cancel
                    </button>
                    <button
                      className={dangerous}
                      disabled={saving}
                      onClick={() =>
                        void send(
                          { operation: "delete", name: profile.name },
                          () =>
                            edit(
                              profiles.length > 1
                                ? { kind: "manage", name: "" }
                                : undefined,
                            ),
                        )
                      }
                    >
                      Delete
                    </button>
                  </>
                ) : (
                  <>
                    <div className="min-w-0 flex-1">
                      <span className="block truncate font-medium text-ink">
                        {profile.name}
                      </span>
                      <small className="block text-xs text-muted">
                        {contents(profile)}
                      </small>
                    </div>
                    <button
                      aria-label={"Rename " + profile.name}
                      title="Rename"
                      disabled={saving}
                      onClick={() =>
                        edit({
                          kind: "manage",
                          name: profile.name,
                          from: profile.name,
                        })
                      }
                    >
                      <Pencil />
                    </button>
                    <button
                      className={danger}
                      aria-label={"Delete " + profile.name}
                      title="Delete"
                      disabled={saving}
                      onClick={() =>
                        edit({
                          kind: "manage",
                          name: "",
                          deleting: profile.name,
                        })
                      }
                    >
                      <Trash2 />
                    </button>
                  </>
                )}
              </li>
            ))}
          </ul>
          {error && (
            <p role="alert" className={alert}>
              {error}
            </p>
          )}
          <p className="mt-3 mb-0 text-sm text-muted">
            Deleting a profile leaves what is deployed as it is.
          </p>
        </Dialog>
      )}
    </>
  );
}
