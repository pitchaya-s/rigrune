import { ChevronRight, FolderCode } from "lucide-react";
import { useState } from "react";
import { short } from "../app/navigation";
import { cn, line, option, primary } from "../components/ui";
import type { Snapshot } from "../lib/types";
import { expandPath } from "../settings/Paths";

/** Projects that say in a file which resources they need. */
export function ProjectFiles({
  snapshot: { home, projectFiles = [] },
  open,
}: {
  snapshot: Snapshot;
  open: (folder: string) => void;
}) {
  const [value, setValue] = useState("");
  const folder = expandPath(value, home);
  return (
    <>
      <p>
        A project can list the skills, agents, commands and MCP servers it needs
        in a file named <code>apm.yml</code>. RigRune installs them into a
        collection and deploys it to that project.
      </p>
      {projectFiles.map(({ path, group }) => (
        <button key={path} className={option} onClick={() => open(path)}>
          <FolderCode />
          <div className="min-w-0">
            <b className="font-medium">{path.split("/").at(-1)}</b>
            <small className="mt-0.5 block">{short(path, home)}</small>
          </div>
          <span className="ml-auto shrink-0 text-sm text-muted">
            {group ? "In " + group : "Not installed"}
          </span>
          <ChevronRight className="shrink-0 text-muted" />
        </button>
      ))}
      <form
        className={projectFiles.length ? "mt-5" : undefined}
        onSubmit={(e) => {
          e.preventDefault();
          if (folder) open(folder);
        }}
      >
        <label htmlFor="project-folder">
          {projectFiles.length ? "Another project" : "Project folder"}
        </label>
        <div className={line}>
          <input
            id="project-folder"
            required
            spellCheck={false}
            placeholder="~/projects/example"
            value={value}
            onChange={(e) => setValue(e.target.value)}
          />
          <button className={cn(primary, "flex-none whitespace-nowrap")}>
            Review
          </button>
        </div>
      </form>
      <p>
        To write the file, choose Save to a project in the menu of a collection.
      </p>
    </>
  );
}
