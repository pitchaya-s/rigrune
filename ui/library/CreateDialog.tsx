import { useState } from "react";
import type { LibraryWorkspace } from "../app/useLibraryWorkspace";
import { all } from "../app/navigation";
import { CollectionField } from "../components/CollectionChoice";
import { DialogActions } from "../components/Dialog";
import { cn, primary, seg, segButton } from "../components/ui";
import type { Entry } from "../discover/catalog";
import { AddServers } from "./AddServers";

const types = {
  Skill:
    "Instructions a harness opens when a task matches the description. Skills work in every harness.",
  Agent:
    "A separate assistant with its own instructions, which a harness hands work to when the description matches.",
  Command: "A prompt you run by typing its name after a slash.",
  MCP: "A program or website that gives a harness more tools.",
};
export type Kind = keyof typeof types;

/** Starts a resource in the library. */
export function CreateDialog({
  model,
  initial,
  reveal,
  setup,
}: {
  model: LibraryWorkspace;
  initial: Kind;
  /** Shows a new MCP server on the page that asked for it. */
  reveal?: (id: string) => void;
  /** A server from Discover. It needs no choice of type. */
  setup?: Entry;
}) {
  const [kind, setKind] = useState(initial);
  const {
    dialogs: { setModal },
    actions: { show },
  } = model;
  return (
    <>
      {!setup && (
        <div className={cn(seg, "w-fit")} role="group" aria-label="Type">
          {(Object.keys(types) as Kind[]).map((value) => (
            <button
              key={value}
              type="button"
              className={segButton}
              aria-pressed={kind === value}
              onClick={() => setKind(value)}
            >
              {value === "MCP" ? "MCP server" : value}
            </button>
          ))}
        </div>
      )}
      <p className={cn("my-3 text-sm text-muted", !setup && "min-h-10")}>
        {setup ? setup.description : types[kind]}
      </p>
      {kind === "MCP" ? (
        <AddServers
          model={model}
          setup={setup}
          added={(id) => {
            setModal(undefined);
            (reveal ?? show)(id);
          }}
        />
      ) : (
        <CreateDocument model={model} kind={kind} />
      )}
    </>
  );
}

/** A skill, agent or command, which opens in the editor once it exists. */
function CreateDocument({
  model,
  kind,
}: {
  model: LibraryWorkspace;
  kind: Exclude<Kind, "MCP">;
}) {
  const {
    snapshot: { catalog, version, inventory },
    group,
    library: { busy, load },
    editor,
    dialogs: { setModal },
    actions: { navigate },
  } = model;
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [collection, setCollection] = useState(group);
  const target = collection.trim();
  // A trailing hyphen is fine while typing the next word.
  const final = name.replace(/-+$/, "");
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        const before = new Set(inventory.items.map((r) => r.id));
        void load(
          {
            action: "create",
            version,
            kind,
            name: final,
            description,
            group: target,
          },
          (data) => {
            setModal(undefined);
            navigate(target ? "group:" + target : all);
            const created = data.inventory.items.find((r) => !before.has(r.id));
            if (created) editor.inspect(created.id);
          },
        );
      }}
    >
      <label>
        Name
        <input
          autoFocus
          required
          className="mt-1.5"
          maxLength={64}
          autoComplete="off"
          spellCheck={false}
          placeholder={
            {
              Skill: "release-notes",
              Agent: "code-reviewer",
              Command: "fix-issue",
            }[kind]
          }
          value={name}
          // Harnesses share one rule for names, so write them that way.
          onChange={(e) =>
            setName(
              e.target.value
                .toLowerCase()
                .replace(/[^a-z0-9]+/g, "-")
                .replace(/^-/, ""),
            )
          }
        />
      </label>
      <label>
        {kind === "Command" ? "What it does (optional)" : "When to use it"}
        <textarea
          className="mt-1.5 block h-19 bg-surface p-2.5 text-sm [font-family:inherit]"
          required={kind !== "Command"}
          maxLength={1024}
          placeholder={
            {
              Skill: "Use when writing release notes or a changelog entry.",
              Agent: "Use after changing code, to look for bugs and risks.",
              Command: "Fixes a GitHub issue by number.",
            }[kind]
          }
          value={description}
          onChange={(e) => setDescription(e.target.value)}
        />
      </label>
      <CollectionField
        catalog={catalog}
        value={collection}
        choose={setCollection}
        disabled={busy}
        optional
      />
      <DialogActions cancel={() => setModal(undefined)} busy={busy}>
        <button className={primary} disabled={busy || !final}>
          Create {kind.toLowerCase()}
        </button>
      </DialogActions>
    </form>
  );
}
