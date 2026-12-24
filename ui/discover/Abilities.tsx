import { useEffect, useState } from "react";
import { FileText, RefreshCw, TriangleAlert } from "lucide-react";
import { chip, chips, cn } from "../components/ui";
import { call, type Machine } from "../lib/hosts";

export type Found = {
  /** Where the resource is in its repository. */
  path?: string;
  file: string;
  line?: number;
  text: string;
  notable: boolean;
};
export type Group = {
  what: string;
  notable: boolean;
  /** The text alone says enough, such as a file or a web address. */
  brief: boolean;
  found: Found[];
  more: number;
};

const FEW = 3;

/** What something would let an agent do, from the patterns RigRune knows. */
export function Abilities({
  machine,
  request,
  updating,
  several = false,
  open,
}: {
  machine: Machine;
  /** What to look at: paths in a repository, or a package. */
  request: object;
  /** Lists only what the installed files can't do yet. */
  updating?: boolean;
  /** It is about more than one resource, so each file needs its name. */
  several?: boolean;
  /** Shows the place in the file. */
  open?: (found: Found) => void;
}) {
  const [groups, setGroups] = useState<Group[]>();
  const [error, setError] = useState("");
  const [attempt, retry] = useState(0);
  const query = JSON.stringify(request);
  useEffect(() => {
    let current = true;
    setError("");
    setGroups(undefined);
    call<{ can: Group[] }>(machine, {
      action: "abilities",
      ...JSON.parse(query),
    })
      .then((data) => {
        if (current) setGroups(data.can);
      })
      .catch((e) => {
        if (current) setError(String(e).replace(/^(Error: )+/, ""));
      });
    return () => {
      current = false;
    };
  }, [machine, query, attempt]);
  return (
    <AbilityGroups
      {...{ groups, error, updating, several, open }}
      retry={() => retry(attempt + 1)}
    />
  );
}

/** The same for abilities that came with something else. */
export function AbilityGroups({
  groups,
  error,
  retry,
  updating,
  several = false,
  open,
}: {
  /** Missing while its files are read. */
  groups?: Group[];
  error?: string;
  retry?: () => void;
  updating?: boolean;
  several?: boolean;
  open?: (found: Found) => void;
}) {
  const heading = updating ? "What this update adds" : "What this can do";
  return (
    <section className="my-5" aria-label={heading}>
      <h3 className="mt-0">{heading}</h3>
      <div className="overflow-hidden rounded-xl border border-line">
        {error ? (
          <p role="alert" className="m-0 flex items-center gap-3 px-4 py-3">
            <span className="min-w-0 flex-1 text-warn wrap-anywhere">
              {error}
            </span>
            <button onClick={retry}>Retry</button>
          </p>
        ) : !groups ? (
          <p
            role="status"
            className="m-0 flex items-center gap-2 px-4 py-3 text-muted"
          >
            <RefreshCw className="size-3.75 animate-spin" />
            Reading its files…
          </p>
        ) : !groups.length ? (
          <p className="m-0 px-4 py-3">
            {updating
              ? "It adds no scripts, commands or web addresses."
              : "Nothing here runs or goes online on its own."}
          </p>
        ) : (
          groups.map((group) => (
            <Kind
              key={group.what}
              group={group}
              several={several}
              open={open}
            />
          ))
        )}
      </div>
      {!error && (
        <p className="mt-2 mb-0 text-xs text-muted">
          RigRune looks for known patterns and can miss things. Read the files
          too.
        </p>
      )}
    </section>
  );
}

function Kind({
  group: { what, notable, brief, found, more },
  several,
  open,
}: {
  group: Group;
  several: boolean;
  open?: (found: Found) => void;
}) {
  const [all, setAll] = useState(false);
  const few = brief ? 12 : FEW;
  const shown = all ? found : found.slice(0, few);
  const total = found.length + more;
  const Icon = notable ? TriangleAlert : FileText;
  // Servers have no file of their own.
  const place = ({ path, file, line }: Found) => {
    const name = path?.split("/").at(-1);
    const own = several && name && name !== file ? name + "/" + file : file;
    return file === ".mcp.json" ? "" : line ? `${own}:${line}` : own;
  };
  return (
    <div className="flex gap-3 border-b border-line px-4 py-3 last:border-0">
      <Icon
        className={cn(
          "mt-0.5 size-4 shrink-0",
          notable ? "text-warn" : "text-muted",
        )}
      />
      <div className="min-w-0 flex-1">
        <p className="m-0 font-medium text-ink">{what}</p>
        {brief ? (
          <div className={cn(chips, "mt-1.5")}>
            {shown.map((one) => (
              <button
                key={one.path + one.file + one.text}
                className={cn(
                  chip,
                  "font-mono disabled:opacity-100",
                  one.notable && "bg-warn-bg text-warn",
                )}
                disabled={!open}
                title={place(one)}
                onClick={() => open?.(one)}
              >
                {one.text}
              </button>
            ))}
          </div>
        ) : (
          <ul className="m-0 mt-1 list-none space-y-1 p-0 text-xs">
            {shown.map((one) => (
              <li
                key={one.path + place(one) + one.text}
                className="flex flex-wrap items-baseline gap-x-3"
              >
                {open ? (
                  <button
                    className="min-h-0 shrink-0 px-0 py-0.5 text-xs font-normal text-purple hover:bg-transparent hover:underline"
                    onClick={() => open(one)}
                  >
                    {place(one)}
                  </button>
                ) : (
                  place(one) && (
                    <span className="shrink-0 text-muted">{place(one)}</span>
                  )
                )}
                <code className="min-w-0 bg-transparent p-0 wrap-anywhere">
                  {one.text}
                </code>
              </li>
            ))}
          </ul>
        )}
        {total > few && (
          <button
            className="mt-1.5 min-h-0 px-0 py-0.5 text-xs text-muted hover:bg-transparent hover:text-ink"
            aria-expanded={all}
            onClick={() => setAll(!all)}
          >
            {all
              ? more
                ? `Show fewer. ${more} more aren't listed.`
                : "Show fewer"
              : `Show all ${total}`}
          </button>
        )}
      </div>
    </div>
  );
}
