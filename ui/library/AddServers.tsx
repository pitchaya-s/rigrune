import { Prose } from "../components/Prose";
import { useState } from "react";
import { CollectionField } from "../components/CollectionChoice";
import { DialogActions } from "../components/Dialog";
import { alert, cn, primary } from "../components/ui";
import type { LibraryWorkspace } from "../app/useLibraryWorkspace";
import { serverName, type Entry } from "../discover/catalog";
import { useServers, type ServerDraft } from "./useServers";

const secret = /key|token|secret|password|credential/i;

/** A header that takes its key from an environment variable. */
const reference = /^(.*)\$\{([A-Z0-9_]*)\}$/;

const field =
  "my-2! grid! grid-cols-[minmax(0,2fr)_minmax(0,3fr)] items-center gap-x-3 gap-y-1";

/** The server's address, or its command as someone would type it. */
const line = ({ url, command = "", args = [] }: ServerDraft["config"]) =>
  url ??
  [command, ...args]
    .map((word) =>
      /[\s"'\\<>$&|;]/.test(word) ? `'${word.replaceAll("'", "'\\''")}'` : word,
    )
    .join(" ");

/** What a server can't run without comes first. */
const sorted = (
  env: Record<string, string>,
  about: Map<string, { required: boolean }>,
) =>
  Object.entries(env).sort(
    ([a], [b]) =>
      Number(about.get(b)?.required ?? false) -
      Number(about.get(a)?.required ?? false),
  );

/** Adds MCP servers from what a setup page tells people to paste. */
export function AddServers({
  model,
  setup,
  added,
}: {
  model: LibraryWorkspace;
  /** A server from Discover, with what its publisher says it needs. */
  setup?: Entry;
  added: (id: string) => void;
}) {
  const {
    snapshot: { catalog, version, inventory },
    group,
    library: { busy, load, request },
    dialogs: { setModal },
  } = model;
  const known = setup?.setup;
  const { text, setText, servers, edit, problem } = useServers(
    request,
    known ? line(known.config) : "",
    ({ name, config, ...server }) => ({
      ...server,
      name: setup ? serverName(setup) : name,
      config: {
        ...config,
        ...(known?.config.env && {
          env: { ...known.config.env, ...config.env },
        }),
        ...(known?.config.headers && {
          headers: { ...known.config.headers, ...config.headers },
        }),
      },
    }),
  );
  const about = new Map(known?.variables.map((v) => [v.name, v]));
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
            origin: setup && "MCP registry / " + setup.name,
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
        {!setup
          ? "Command, URL or config"
          : known?.config.url
            ? "URL"
            : "Command"}
        <textarea
          autoFocus={!setup}
          required
          spellCheck={false}
          className={cn(
            "mt-1.5 block bg-surface p-2.5 font-mono text-xs",
            setup ? "h-16" : "h-26",
          )}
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
        !servers.length &&
        !setup && (
          <p className="my-3 text-sm text-muted">
            Paste what the server's setup page gives you. RigRune reads it and
            doesn't run anything.
          </p>
        )
      )}
      <div className="divide-y divide-line">
        {servers.map(({ name, config, notes, newest, skip }, i) => {
          const { env = {}, headers = {} } = config;
          const named = Object.entries(headers).flatMap(([header, value]) => {
            const [, scheme = "", variable] = value.match(reference) ?? [];
            return variable == null ? [] : [{ header, scheme, variable }];
          });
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
              {!setup && (
                <p className="my-2 font-mono text-xs wrap-anywhere text-muted">
                  {line(config)}
                  {Object.entries(headers)
                    .filter(([, value]) => !reference.test(value))
                    .map(([header, value]) => (
                      <span key={header} className="block">
                        {header}: {value}
                      </span>
                    ))}
                </p>
              )}
              {!skip &&
                sorted(env, about).map(([key, value]) => (
                  <label key={key} className={field}>
                    <span className="font-mono text-xs font-normal wrap-anywhere">
                      {key}
                    </span>
                    <input
                      type={
                        (about.get(key)?.secret ?? secret.test(key))
                          ? "password"
                          : "text"
                      }
                      autoComplete="off"
                      spellCheck={false}
                      required={about.get(key)?.required}
                      placeholder={
                        about.get(key)?.required
                          ? "Required"
                          : "Leave empty to skip it"
                      }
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
                    {about.get(key)?.description && (
                      <small className="col-start-2 font-normal">
                        {about.get(key)!.description}
                      </small>
                    )}
                  </label>
                ))}
              {!skip &&
                named.map(({ header, scheme, variable }) => (
                  <label key={header} className={field}>
                    <span className="font-mono text-xs font-normal wrap-anywhere">
                      {header}
                      {scheme && ": " + scheme}
                    </span>
                    <input
                      autoComplete="off"
                      spellCheck={false}
                      maxLength={64}
                      pattern="[A-Z_][A-Z0-9_]*"
                      title="Start the variable's name with a letter"
                      placeholder="Variable name, or leave empty"
                      value={variable}
                      onChange={(e) => {
                        const name = e.target.value
                          .toUpperCase()
                          .replace(/[^A-Z0-9]/g, "_");
                        edit(i, {
                          config: {
                            ...config,
                            headers: {
                              ...headers,
                              [header]: scheme + "${" + name + "}",
                            },
                          },
                        });
                      }}
                    />
                    {about.get(header)?.description && (
                      <small className="col-start-2 font-normal">
                        {about.get(header)!.description}
                      </small>
                    )}
                  </label>
                ))}
              {!skip && named.length > 0 && (
                <p className="my-2 text-xs text-muted">
                  Name the environment variable that holds the key, and set it
                  where your harnesses start. Don't put the key itself here.
                </p>
              )}
              {!skip && Object.keys(env).length > 0 && (
                <p className="my-2 text-xs text-muted">
                  These values stay in a private file on this machine. Harness
                  settings get a connection to the server without them.
                </p>
              )}
              {!skip && newest && (
                <p className="my-2 text-xs text-muted">
                  <code>{newest}</code> has no fixed version, so a new release
                  can change what runs. Add a version to decide when that
                  happens.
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
