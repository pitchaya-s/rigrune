import { useState } from "react";
import { CollectionFolder } from "../components/CollectionFolder";
import { Dialog, DialogActions } from "../components/Dialog";
import {
  adopt,
  alert,
  cn,
  member,
  members,
  primary,
  seg,
  segButton,
} from "../components/ui";
import { call, type Machine } from "../lib/hosts";
import type { Catalog } from "../lib/types";
import { scope } from "../usage/useReport";
import type { Repository } from "./git";

const choices = ["All collections", "Some", "None"] as const;
type Send = (typeof choices)[number];
const about: Record<Send, string> = {
  "All collections": "New ones go there too. You review everything first.",
  Some: "Changes to collections that are already in the repository go there as well.",
  None: "This computer only gets changes.",
};

/** Connects a repository, or changes what a connected one syncs. */
export function ConnectRepository({
  machine,
  catalog,
  repository,
  taken,
  noted,
  configured,
  connected,
  close,
}: {
  machine: Machine;
  catalog: Catalog;
  repository?: Repository;
  /** Collections that sync with another repository, with its name. */
  taken: Map<string, string>;
  /** The other repository that has the notes. */
  noted?: string;
  /** The other repository that has the config. */
  configured?: string;
  connected: (url: string, all: Repository[]) => void;
  close: () => void;
}) {
  const [url, setUrl] = useState("");
  const [send, setSend] = useState<Send>(
    !repository || repository.all
      ? "All collections"
      : repository.send
        ? "Some"
        : "None",
  );
  const [picked, setPicked] = useState(repository?.collections ?? []);
  const [deployments, setDeployments] = useState(
    repository?.deployments ?? true,
  );
  const [memory, setMemory] = useState(repository?.memory ?? false);
  const [config, setConfig] = useState(
    repository ? !!repository.config : !configured,
  );
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const groups = catalog.groups.filter((name) => !taken.has(name));

  async function submit() {
    setBusy(true);
    setError("");
    try {
      const found = await call<{
        connected: string;
        repositories: Repository[];
      }>(machine, {
        action: "sync",
        operation: "connect",
        url: repository?.url ?? url.trim(),
        all: send === "All collections",
        collections:
          send === "Some" ? picked.filter((n) => groups.includes(n)) : [],
        send: send !== "None",
        deployments,
        memory,
        config,
      });
      const now = found.repositories.find((r) => r.url === found.connected);
      if (memory && !now?.memory)
        throw Error(
          `Notes don't sync yet. Update RigRune on ${scope(machine)} first`,
        );
      // A new connection has it on without anyone asking for it.
      if (repository && config && !now?.config)
        throw Error(
          `The config doesn't sync yet. Update RigRune on ${scope(machine)} first`,
        );
      close();
      connected(found.connected, found.repositories);
    } catch (e) {
      setError(String(e));
      setBusy(false);
    }
  }
  return (
    <Dialog
      title={repository ? "Change what syncs" : "Connect repository"}
      close={close}
      busy={busy}
    >
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void submit();
        }}
      >
        {repository ? (
          <p className="mt-0 mb-4 wrap-anywhere">{repository.name}</p>
        ) : (
          <>
            <label className="mt-2 block font-medium">
              Git repository
              <input
                autoFocus
                className="mt-1.5"
                value={url}
                required
                disabled={busy}
                placeholder="OWNER/NAME"
                spellCheck={false}
                autoComplete="off"
                onChange={(e) => {
                  setUrl(e.target.value);
                  setError("");
                }}
              />
            </label>
            <p className="mt-2 mb-4 text-sm leading-relaxed text-muted">
              A repository on GitHub, or any address Git can use. Make it
              private, because everyone who can open it can read what you send.
              Everything in it comes to this computer.
            </p>
          </>
        )}
        <h3 className="mt-0 mb-1.5 text-sm font-medium text-ink">
          Collections to send
        </h3>
        <div className={cn(seg, "w-max")} role="group" aria-label="Send">
          {choices.map((name) => (
            <button
              key={name}
              type="button"
              className={segButton}
              aria-pressed={send === name}
              disabled={busy}
              onClick={() => setSend(name)}
            >
              {name}
            </button>
          ))}
        </div>
        <p className="mt-2 mb-0 text-sm leading-relaxed text-muted">
          {about[send]}
        </p>
        {send === "Some" && (
          <div
            className={cn(
              members,
              "mt-2 rounded-lg border border-line p-1",
              !groups.length && "p-2.75",
            )}
          >
            {groups.length
              ? groups.map((name) => (
                  <label key={name} className={member}>
                    <input
                      type="checkbox"
                      disabled={busy}
                      checked={picked.includes(name)}
                      onChange={() =>
                        setPicked(
                          picked.includes(name)
                            ? picked.filter((n) => n !== name)
                            : [...picked, name],
                        )
                      }
                    />
                    <CollectionFolder name={name} catalog={catalog} />
                    <span className="min-w-0 truncate">{name}</span>
                  </label>
                ))
              : "You have no collections yet."}
          </div>
        )}
        {taken.size > 0 && send !== "None" && (
          <p className="mt-2 mb-0 text-sm leading-relaxed text-muted">
            {[...taken]
              .map(([name, other]) => `${name} syncs with ${other}.`)
              .join(" ")}
          </p>
        )}
        {send !== "None" && (
          <label className={cn(adopt, "mb-0")}>
            <input
              type="checkbox"
              disabled={busy}
              checked={deployments}
              onChange={(e) => setDeployments(e.target.checked)}
            />
            Suggest the same harnesses on other computers
          </label>
        )}
        {!configured && (
          <label className={cn(adopt, "mb-0")}>
            <input
              type="checkbox"
              disabled={busy}
              checked={config}
              onChange={(e) => setConfig(e.target.checked)}
            />
            Sync the config for every harness
          </label>
        )}
        {!noted && (
          <label className={cn(adopt, "mb-0")}>
            <input
              type="checkbox"
              disabled={busy}
              checked={memory}
              onChange={(e) => setMemory(e.target.checked)}
            />
            Sync the notes Claude Code keeps about your projects
          </label>
        )}
        {!noted && memory && (
          <p className="mt-1.5 mb-0 text-sm leading-relaxed text-muted">
            Notes can say private things, and everyone who can open the
            repository can read them. A note only goes to computers that have
            its project.
          </p>
        )}
        {error && (
          <p
            role="alert"
            className={cn(alert, "mt-3 mb-0 text-sm wrap-anywhere")}
          >
            {error}
          </p>
        )}
        <DialogActions cancel={close} busy={busy}>
          <button
            className={primary}
            disabled={busy || (!repository && !url.trim())}
          >
            {repository ? "Save" : busy ? "Connecting…" : "Connect"}
          </button>
        </DialogActions>
      </form>
    </Dialog>
  );
}
