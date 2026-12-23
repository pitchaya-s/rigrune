import { Prose } from "../components/Prose";
import { useState } from "react";
import { CollectionField } from "../components/CollectionChoice";
import { DialogActions } from "../components/Dialog";
import { alert, cn, primary } from "../components/ui";
import type { LibraryWorkspace } from "../app/useLibraryWorkspace";
import { useServers } from "./useServers";

const secret = /key|token|secret|password|credential/i;

/** Adds MCP servers from what a setup page tells people to paste. */
export function AddServers({
  model,
  added,
}: {
  model: LibraryWorkspace;
  added: (id: string) => void;
}) {
  const {
    snapshot: { catalog, version, inventory },
    group,
    library: { busy, load, request },
    dialogs: { setModal },
  } = model;
  const { text, setText, servers, edit, problem } = useServers(request);
  const [collection, setCollection] = useState(group);
  const target = collection.trim();
  const chosen = servers.filter((server) => !server.skip);
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        const before = new Set(inventory.items.map((r) => r.id));
        void load(
          {
            action: "mcpadd",
            version,
            group: target,
            servers: chosen.map(({ name, config }) => ({ name, config })),
          },
          (data) => {
            const created = data.inventory.items.find(
              (r) => r.kind === "MCP" && !before.has(r.id),
            );
            if (created) added(created.id);
          },
        );
      }}
    >
      <label>
        Command, URL or config
        <textarea
          autoFocus
          required
          spellCheck={false}
          className="mt-1.5 block h-26 bg-surface p-2.5 font-mono text-xs"
          placeholder={
            "npx -y @upstash/context7-mcp\nhttps://mcp.example.com/mcp\nclaude mcp add …\n" +
            '{ "mcpServers": { … } }'
          }
          value={text}
          onChange={(e) => setText(e.target.value)}
        />
      </label>
      {problem ? (
        <p role="alert" className={cn(alert, "my-3 text-sm wrap-anywhere")}>
          <Prose>{problem}</Prose>
        </p>
      ) : (
        !servers.length && (
          <p className="my-3 text-sm text-muted">
            Paste what the server's setup page gives you. RigRune reads it and
            doesn't run anything.
          </p>
        )
      )}
      <div className="divide-y divide-line">
        {servers.map(({ name, config, notes, skip }, i) => {
          const { url, command, args = [], env = {} } = config;
          const shown =
            url ??
            [command, ...args]
              .map((word) => (/[\s"'\\]/.test(word!) ? `'${word}'` : word))
              .join(" ");
          return (
            <fieldset
              key={i}
              className="m-0 border-0 px-0 py-3"
              disabled={busy}
              aria-label={name}
            >
              <div className="flex items-end gap-3">
                <label className="m-0! min-w-0 flex-1">
                  Name
                  <input
                    required={!skip}
                    disabled={skip}
                    className="mt-1.5"
                    maxLength={128}
                    autoComplete="off"
                    spellCheck={false}
                    pattern="[A-Za-z0-9_\-][A-Za-z0-9_.\-]*"
                    title="Use letters, digits, hyphens and underscores"
                    value={name}
                    onChange={(e) => edit(i, { name: e.target.value })}
                  />
                </label>
                {servers.length > 1 && (
                  <label className="mx-0! my-2! flex! items-center gap-2 font-normal!">
                    <input
                      type="checkbox"
                      checked={!skip}
                      onChange={() => edit(i, { skip: !skip })}
                    />
                    Add
                  </label>
                )}
              </div>
              <p className="my-2 font-mono text-xs wrap-anywhere text-muted">
                {shown}
              </p>
              {!skip &&
                Object.entries(env).map(([key, value]) => (
                  <label
                    key={key}
                    className="my-2! grid! grid-cols-[minmax(0,2fr)_minmax(0,3fr)] items-center gap-3"
                  >
                    <span className="font-mono text-xs font-normal wrap-anywhere">
                      {key}
                    </span>
                    <input
                      type={secret.test(key) ? "password" : "text"}
                      autoComplete="off"
                      spellCheck={false}
                      placeholder="Leave empty to skip it"
                      value={value}
                      onChange={(e) =>
                        edit(i, {
                          config: {
                            ...config,
                            env: { ...env, [key]: e.target.value },
                          },
                        })
                      }
                    />
                  </label>
                ))}
              {!skip && Object.keys(env).length > 0 && (
                <p className="my-2 text-xs text-muted">
                  These values stay in a private file on this machine. Harness
                  settings get a connection to the server without them.
                </p>
              )}
              {!skip &&
                notes.map((note) => (
                  <p key={note} className="my-2 text-xs text-warn">
                    <Prose>{note}</Prose>
                  </p>
                ))}
            </fieldset>
          );
        })}
      </div>
      <CollectionField
        catalog={catalog}
        value={collection}
        choose={setCollection}
        disabled={busy}
        optional
      />
      <DialogActions cancel={() => setModal(undefined)} busy={busy}>
        <button className={primary} disabled={busy || !chosen.length}>
          {chosen.length > 1 ? `Add ${chosen.length} servers` : "Add server"}
        </button>
      </DialogActions>
    </form>
  );
}
