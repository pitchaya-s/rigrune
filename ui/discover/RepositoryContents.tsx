import { ArrowLeft } from "lucide-react";
import { change, cn, goBack, line, primary } from "../components/ui";
import { ViewToggle } from "../components/ViewToggle";
import { toggle } from "../lib/types";
import { usePreferences } from "../settings/preferences";
import {
  pathsNoun,
  repositoryEntries,
  type Entry,
  type Kinds,
} from "./catalog";
import { Cards, type CardActions } from "./MarketplaceCards";

export type Tree = {
  paths: string[];
  revision: string;
  kinds?: Kinds;
  /** The MCP servers a plugin sets up. */
  servers?: Entry[];
};

/** What a repository or a plugin has, to choose from. */
export function RepositoryContents({
  repo,
  tree,
  plugin,
  paths,
  setPaths,
  back,
  review,
  actions,
}: {
  repo: string;
  tree: Tree;
  plugin?: Entry;
  paths: string[];
  setPaths: (paths: string[]) => void;
  back: () => void;
  review: () => void;
  actions: CardActions;
}) {
  const {
    discoverView: [view, setView],
  } = usePreferences();
  const servers = (tree.servers ?? []).map((server) => ({
    ...server,
    sources: plugin?.sources,
  }));
  const all = paths.length === tree.paths.length;
  return (
    <div>
      <button className={goBack} onClick={back}>
        <ArrowLeft /> Back to {plugin ? "results" : "GitHub"}
      </button>
      <div className={cn(line, "my-4 flex-wrap")}>
        <div className="min-w-0 wrap-anywhere">
          <h2>
            {plugin ? (plugin.title ?? plugin.name) : repo}
            <em>{tree.paths.length + servers.length}</em>
          </h2>
          <small>
            {plugin ? repo + " at " : "Commit "}
            <code>{tree.revision.slice(0, 10)}</code>
          </small>
        </div>
        <ViewToggle view={view} onChange={setView} className="ml-auto" />
        {tree.paths.length > 1 && (
          <button onClick={() => setPaths(all ? [] : tree.paths)}>
            {all ? "Select none" : "Select all"}
          </button>
        )}
        {tree.paths.length > 0 && (
          <button className={primary} disabled={!paths.length} onClick={review}>
            Review {paths.length}{" "}
            {paths.length ? pathsNoun(paths, tree.kinds) : "items"}
          </button>
        )}
      </div>
      {plugin?.description && (
        <p className="mt-0 mb-5 max-w-[80ch]">{plugin.description}</p>
      )}
      {!tree.paths.length && !servers.length && (
        <p className={change}>
          {plugin
            ? "This plugin has no skills, agents, commands, hooks or MCP servers that RigRune can install."
            : "No skills, agents, commands or hooks found in this repository."}
        </p>
      )}
      <Cards
        {...actions}
        entries={[
          ...repositoryEntries(repo, tree.revision, tree.paths, tree.kinds),
          ...servers,
        ]}
        selection={{ paths, toggle: (path) => setPaths(toggle(paths, path)) }}
      />
    </div>
  );
}
