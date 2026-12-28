import { MessagesSquare, NotebookPen } from "lucide-react";
import { useState, type ComponentProps } from "react";
import { cn, tab } from "../components/ui";
import { WorkspaceBar } from "../components/WorkspacePanels";
import { Memory } from "../memory/Memory";
import { Sessions } from "../sessions/Sessions";

const tabs = [
  { page: "sessions", label: "Sessions", icon: <MessagesSquare /> },
  { page: "memory", label: "Memory", icon: <NotebookPen /> },
] as const;
type Tab = (typeof tabs)[number]["page"];

/** What was said in each harness, and what Claude Code noted down from it. */
export function SessionsPage({
  page,
  changePage,
  ...props
}: ComponentProps<typeof Memory> & {
  page: Tab;
  changePage: (page: Tab) => void;
}) {
  // A search stays while someone looks at the other tab.
  const [seen, see] = useState<Tab[]>([page]);
  if (!seen.includes(page)) see([...seen, page]);
  return (
    <main
      data-page={page}
      className="col-[2/-1] row-[1/-1] flex min-w-0 flex-col overflow-hidden"
    >
      <WorkspaceBar
        title="Sessions &amp; memory"
        className="mx-0 mb-0 px-6.5 max-[1150px]:px-3.5 max-[1100px]:mx-0 max-[1100px]:px-3.5"
      >
        {tabs.map(({ page: name, label, icon }) => (
          <button
            key={name}
            className={tab}
            aria-pressed={name === page}
            onClick={() => changePage(name)}
          >
            {icon}
            {label}
          </button>
        ))}
      </WorkspaceBar>
      {tabs
        .filter(({ page: name }) => seen.includes(name))
        .map(({ page: name }) => (
          <div
            key={name}
            className={cn(
              "min-h-0 flex-1 flex-col",
              name === page ? "flex" : "hidden",
            )}
          >
            {name === "sessions" ? (
              <Sessions machine={props.machine} snapshot={props.snapshot} />
            ) : (
              <Memory {...props} />
            )}
          </div>
        ))}
    </main>
  );
}
