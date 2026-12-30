import { useNow } from "../lib/now";
import { displayName, kindName } from "../lib/kinds";
import { Folder, House } from "lucide-react";
import { useState, type ReactNode } from "react";
import { short } from "../app/navigation";
import { Filter } from "../components/FilterMenu";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import {
  gridHeader,
  gridRow,
  sortRows,
  useTableSort,
} from "../components/ResourceGrid";
import { ResourceIcon } from "../components/resources/ResourceIcon";
import { resolveIcon } from "../components/resources/icons";
import { PageHeader } from "../components/WorkspacePanels";
import {
  alert,
  change,
  cn,
  outline,
  placeholder,
  toolbar,
} from "../components/ui";
import {
  ago,
  loadedAt,
  tokenCount,
  type useActivity,
} from "../library/activity";
import { cleanable } from "../library/cleanable";
import type { Snapshot } from "../lib/types";

type SortKey = "name" | "kind" | "tokens" | "used";
const columns: [SortKey, string, boolean?][] = [
  ["name", "Resource"],
  ["kind", "Type"],
  ["tokens", "Tokens", true],
  ["used", "Last used"],
];
const grid = {
  gridTemplateColumns: "minmax(0,1fr) 120px 110px 120px",
};

/** What each harness loads before the first message of a session. */
export function Context({
  snapshot,
  activity: { data, problem, reload },
  show,
  showUnused,
}: {
  snapshot: Snapshot;
  activity: ReturnType<typeof useActivity>;
  show: (id: string) => void;
  showUnused: () => void;
}) {
  const { catalog, home, harnesses } = snapshot;
  const [project, setProject] = useState("");
  const [chosen, choose] = useState("");
  const now = useNow();
  const { sort, heading } = useTableSort<SortKey>();
  const place = catalog.projects.includes(project) ? project : "";
  const header = (button?: ReactNode) => (
    <PageHeader
      scrolls
      title="Context"
      below={
        catalog.projects.length > 0 && (
          <div className={cn(toolbar, "-ml-2.25")}>
            <Filter
              name="Every project"
              label="Session folder"
              value={place}
              options={[
                { value: "", label: "Every project", icon: <House /> },
                ...catalog.projects.map((value) => ({
                  value,
                  label: short(value, home),
                  icon: <Folder />,
                })),
              ]}
              onChange={setProject}
            />
          </div>
        )
      }
    >
      {button}
    </PageHeader>
  );
  if (problem)
    return (
      <>
        {header()}
        <div role="alert" className={cn(alert, "flex items-center gap-3")}>
          <span className="mr-auto">Couldn’t read session logs. {problem}</span>
          <button className={outline} onClick={reload}>
            Retry
          </button>
        </div>
      </>
    );
  if (!data)
    return (
      <>
        {header()}
        <p role="status" className={change}>
          Reading session logs…
        </p>
      </>
    );
  const rows = harnesses
    .map(({ name }) => {
      const loaded = loadedAt(snapshot, data, name, place);
      return {
        name,
        loaded,
        total: loaded.reduce((sum, r) => sum + (r.tokens ?? 0), 0),
      };
    })
    .filter((r) => r.loaded.length)
    .sort((a, b) => b.total - a.total);
  const most = Math.max(1, ...rows.map((r) => r.total));
  // Open on a harness with recent sessions rather than one that merely
  // reads another harness's folders.
  const current =
    rows.find((r) => r.name === chosen) ??
    rows.find((r) => data.recorded.includes(r.name)) ??
    rows[0];
  const unused = Object.values(data.items).filter((i) => i.unused).length;
  const idle = !unused && cleanable(snapshot, data).length > 0;
  const list = sortRows(
    (current?.loaded ?? []).map((r) => ({ ...r, name: displayName(r.item) })),
    sort,
    {
      name: (r) => r.name.toLowerCase(),
      kind: (r) => r.item.kind,
      tokens: (r) => -(r.tokens ?? 0),
      used: (r) =>
        r.use?.last ? -Date.parse(r.use.last) : r.use?.unused ? 1 : 0,
    },
  );
  const count = (kinds: string[], one: string, many: string) => {
    const n = (loaded: typeof list) =>
      loaded.filter((r) => kinds.includes(r.item.kind)).length;
    return (loaded: typeof list) =>
      n(loaded) ? n(loaded) + " " + (n(loaded) === 1 ? one : many) : "";
  };
  const parts = [
    count(["Instructions", "Rule"], "instruction file", "instruction files"),
    count(["Skill"], "skill", "skills"),
    count(["Agent"], "agent", "agents"),
    count(["Command"], "command", "commands"),
    count(["MCP"], "MCP server", "MCP servers"),
    count(["Plugins"], "plugin", "plugins"),
  ];
  return (
    <>
      {header(
        (unused > 0 || idle) && (
          <button className={outline} onClick={showUnused}>
            {unused > 0 ? `Review ${unused} unused` : "Clean up skills"}
          </button>
        ),
      )}
      <p className="mt-0 mb-4 max-w-[80ch] text-sm text-muted">
        Estimated tokens your files and plugins add to every session
        {place ? " in this project" : ""}, before the first message.
      </p>
      {!current ? (
        <p className={placeholder}>
          Nothing in this library loads at the start of a session here.
        </p>
      ) : (
        <>
          <ul
            aria-label="Harnesses"
            className="@container m-0 -mx-2 mb-6 list-none p-0"
          >
            {rows.map((r) => (
              <li key={r.name}>
                <button
                  aria-pressed={r.name === current.name}
                  className="grid w-full grid-cols-[150px_minmax(60px,1fr)_72px_minmax(0,1.6fr)] items-center gap-4 rounded-md px-2 py-1.75 text-left hover:bg-bg aria-pressed:bg-pale @max-[700px]:grid-cols-[140px_minmax(60px,1fr)_60px]"
                  onClick={() => choose(r.name)}
                >
                  <span className="flex min-w-0 items-center gap-2 font-medium">
                    <HarnessLogo name={r.name} />
                    <span className="truncate">{r.name}</span>
                  </span>
                  <span aria-hidden className="block">
                    <span
                      style={{ width: (r.total / most) * 100 + "%" }}
                      className="block h-2 min-w-0.5 rounded-r-sm bg-accent"
                    />
                  </span>
                  <span className="text-right font-medium tabular-nums">
                    {tokenCount(r.total)}
                  </span>
                  <span className="truncate text-xs text-muted @max-[700px]:hidden">
                    {parts
                      .map((part) =>
                        part(r.loaded.map((l) => ({ ...l, name: "" }))),
                      )
                      .filter(Boolean)
                      .join(", ")}
                  </span>
                </button>
              </li>
            ))}
          </ul>
          <h2 className="mb-2.5 text-md">Loaded by {current.name}</h2>
          <div>
            <div
              style={grid}
              className={cn(gridHeader, "static px-0 max-[1150px]:px-0")}
            >
              {columns.map(([key, label, high]) => (
                <div key={key} className="flex items-center self-stretch">
                  {heading(key, label, high)}
                </div>
              ))}
            </div>
            {list.map(({ item, tokens, use, contents }) => {
              const label = (
                <>
                  <ResourceIcon
                    className="-ml-1"
                    kind={item.kind}
                    icon={resolveIcon(item, catalog)}
                    color={catalog.labels[item.id]?.icon_color}
                  />
                  <span className="min-w-0">
                    <span className="block truncate">{displayName(item)}</span>
                    <small
                      className="mt-0.5 block truncate text-xs text-muted"
                      title={item.path}
                    >
                      {contents ??
                        short(
                          item.kind === "MCP"
                            ? item.path
                            : item.path.slice(0, item.path.lastIndexOf("/")),
                          home,
                        )}
                    </small>
                  </span>
                </>
              );
              // Plugins aren't in the library, so there is nothing to open.
              const plugin = contents !== undefined;
              return (
                <div
                  key={item.id}
                  style={grid}
                  className={cn(
                    gridRow(false, false),
                    "px-0 max-[1150px]:px-0",
                    plugin && "cursor-default hover:bg-transparent",
                  )}
                  onClick={plugin ? undefined : () => show(item.id)}
                >
                  {plugin ? (
                    <span className="flex min-w-0 items-center gap-2 font-medium">
                      {label}
                    </span>
                  ) : (
                    <button
                      title={"Show " + displayName(item) + " in the library"}
                      className="justify-start gap-2 p-0 text-left font-medium text-ink hover:bg-transparent hover:text-purple"
                    >
                      {label}
                    </button>
                  )}
                  <span className="text-muted">
                    {plugin ? "Plugin" : kindName(item.kind)}
                  </span>
                  <span className="tabular-nums">
                    {tokens ? (
                      tokenCount(tokens)
                    ) : (
                      <span className="text-muted">Not counted</span>
                    )}
                  </span>
                  <span className="text-muted">
                    {use?.last
                      ? ago(use.last, now)
                      : use?.unused
                        ? "Unused"
                        : ""}
                  </span>
                </div>
              );
            })}
          </div>
          <p className="mt-3 text-xs text-muted">
            About four characters make a token. Skills, agents and commands add
            their name and description, and Codex lists skills by name and
            location only. Instructions add their full text. Each MCP server
            decides what its tools add, so test its connection to see. Turn a
            plugin off with <code>/plugin</code> in Claude Code. The harness’s
            own prompt isn’t included.
          </p>
        </>
      )}
    </>
  );
}
