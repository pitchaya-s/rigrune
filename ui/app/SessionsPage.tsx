import { MessagesSquare, NotebookPen } from "lucide-react";
import {
  useContext,
  useState,
  type ComponentProps,
  type ReactNode,
} from "react";
import { PaneItem, PaneSlot } from "../components/Pane";
import { cn, listPage } from "../components/ui";
import { Memory } from "../memory/Memory";
import { Sessions } from "../sessions/Sessions";

const pages = ["sessions", "memory"] as const;
type Page = (typeof pages)[number];

/** What was said in each harness, and what Claude Code noted down from it. */
export function SessionsPage({
  page,
  changePage,
  ...props
}: Omit<ComponentProps<typeof Memory>, "places"> & {
  page: Page;
  changePage: (page: Page) => void;
}) {
  // A search stays while someone looks at the other one.
  const [seen, see] = useState<Page[]>([page]);
  if (!seen.includes(page)) see([...seen, page]);
  const slot = useContext(PaneSlot);
  /** The top of the sidebar, which the open one completes with its projects. */
  const places = (project: string, reset: () => void): ReactNode => (
    <>
      <PaneItem
        icon={<MessagesSquare />}
        label="All sessions"
        current={page === "sessions" && !project}
        onClick={() => (page === "sessions" ? reset() : changePage("sessions"))}
      />
      <PaneItem
        icon={<NotebookPen />}
        label="Memory"
        current={page === "memory" && !project}
        onClick={() => (page === "memory" ? reset() : changePage("memory"))}
      />
    </>
  );
  return (
    <main data-page={page} className={listPage}>
      {pages
        .filter((name) => seen.includes(name))
        .map((name) => (
          <PaneSlot key={name} value={name === page ? slot : null}>
            <div
              className={cn(
                "min-h-0 flex-1 flex-col",
                name === page ? "flex" : "hidden",
              )}
            >
              {name === "sessions" ? (
                <Sessions
                  machine={props.machine}
                  snapshot={props.snapshot}
                  places={places}
                />
              ) : (
                <Memory {...props} places={places} />
              )}
            </div>
          </PaneSlot>
        ))}
    </main>
  );
}
