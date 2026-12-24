import { ArrowLeft, Download, LayoutGrid, RefreshCw } from "lucide-react";
import { useEffect, useState } from "react";
import { short } from "../app/navigation";
import { CollectionField } from "../components/CollectionChoice";
import { FileDifferences } from "../components/FileDifferences";
import { alert, change, cn, goBack, line, primary } from "../components/ui";
import { call, type Machine } from "../lib/hosts";
import { displayName, kindName, kindOrder } from "../lib/kinds";
import type { Difference, Snapshot } from "../lib/types";
import { useHarnesses } from "../settings/preferences";
import { AbilityGroups, type Group } from "./Abilities";

type State = "taken" | "updated" | "new" | "edited" | "same";
type Item = {
  kind: string;
  name: string;
  /** The repository it is in. The project's own have none. */
  from: string | null;
  commit: string | null;
  state: State;
};
export type Left = { name: string; why: string; kept: boolean };
type Found = {
  folder: string;
  name: string;
  group: string;
  /** The collection has other things in it. */
  shared: boolean;
  /** None when the file leaves them open. */
  harnesses: string[] | null;
  items: Item[];
  removed: { kind: string; name: string }[];
  left: Left[];
  can: Group[];
  files: Difference[];
  blocked: boolean;
  changes: boolean;
  review: string;
};
export type Installed = { folder: string; group: string; harnesses: string[] };

const states: Record<State, [text: string, className?: string]> = {
  taken: ["Different in this collection", "text-danger"],
  updated: ["Update", "text-warn"],
  new: ["New", "text-ink"],
  edited: ["Yours stays, because you changed it"],
  same: ["Already there"],
};
const order = Object.keys(states);

export const listed = (names: string[]) =>
  names.length < 2
    ? names.join("")
    : names.slice(0, -1).join(", ") + " and " + names.at(-1);

/** What a project's file asks for, before any of it is installed. */
export function ProjectReview({
  machine,
  snapshot,
  folder,
  back,
  install,
}: {
  machine: Machine;
  snapshot: Snapshot;
  folder: string;
  back: () => void;
  /** Says whether it worked. */
  install: (request: object, after: Installed) => Promise<boolean>;
}) {
  const [found, setFound] = useState<Found>();
  /** What someone typed. The answer says which one it is until then. */
  const [group, setGroup] = useState<string>();
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [attempt, retry] = useState(0);
  const { enabled } = useHarnesses(snapshot.harnesses);
  const { version } = snapshot;
  const chosen = group?.trim();
  useEffect(() => {
    if (chosen === "") return;
    let current = true;
    setLoading(true);
    setError("");
    const timer = window.setTimeout(
      () =>
        call<Found>(machine, {
          action: "project",
          operation: "install",
          folder,
          group: chosen,
        })
          .then((data) => current && setFound(data))
          .catch((e) => {
            if (current) setError(String(e).replace(/^(Error: )+/, ""));
          })
          .finally(() => current && setLoading(false)),
      chosen === undefined ? 0 : 400,
    );
    return () => {
      current = false;
      window.clearTimeout(timer);
    };
  }, [machine, folder, chosen, version, attempt]);

  const ready = (name: string) =>
    enabled(name) && (snapshot.guide?.ready.includes(name) ?? true);
  const harnesses = found?.harnesses?.filter(ready) ?? [];
  const absent = found?.harnesses?.filter((name) => !ready(name)) ?? [];
  const items =
    found &&
    [...found.items].sort(
      (a, b) =>
        order.indexOf(a.state) - order.indexOf(b.state) ||
        kindOrder.indexOf(a.kind) - kindOrder.indexOf(b.kind) ||
        a.name.localeCompare(b.name),
    );
  const taken = items?.filter((item) => item.state === "taken") ?? [];
  const out = found?.left.filter((one) => !one.kept) ?? [];
  const notes = found?.left.filter((one) => one.kept) ?? [];
  const nothing = found && !found.changes && !found.items.length;
  async function save() {
    if (!found) return;
    const { folder, group, review } = found;
    const done = await install(
      { action: "project", operation: "install", folder, group, review },
      { folder, group, harnesses },
    );
    // Most often something changed since, which shows when it's read again.
    if (!done) retry((n) => n + 1);
  }
  return (
    <>
      <button className={goBack} onClick={back}>
        <ArrowLeft /> Back to projects
      </button>
      <div className={cn(line, "flex-wrap")}>
        <div className="min-w-0 wrap-anywhere">
          <h2>{found?.name ?? folder.split("/").at(-1)}</h2>
          <small>{short(folder, snapshot.home)}/apm.yml</small>
        </div>
        <div className="flex flex-wrap items-end gap-3">
          {found && (
            <div className="w-52 text-xs">
              <CollectionField
                catalog={snapshot.catalog}
                value={group ?? found.group}
                choose={setGroup}
              />
            </div>
          )}
          <button
            className={primary}
            disabled={
              !found ||
              loading ||
              !!error ||
              found.blocked ||
              nothing ||
              chosen === ""
            }
            onClick={() => void save()}
          >
            {found?.changes === false ? <LayoutGrid /> : <Download />}
            {found?.changes === false ? "Deploy" : "Install"}
          </button>
        </div>
      </div>
      {error && (
        <div role="alert" className={cn(alert, line, "mt-4")}>
          {error}
          <button onClick={() => retry(attempt + 1)}>Retry</button>
        </div>
      )}
      {!found && !error && (
        <p role="status" className={cn(change, "mt-4 flex items-center gap-2")}>
          <RefreshCw className="size-3.75 animate-spin text-purple" />
          Reading what the project asks for…
        </p>
      )}
      {found && items && (
        <>
          <p className="max-w-[80ch]">
            {nothing
              ? "RigRune can't install anything from this file."
              : harnesses.length
                ? `Next, you review the deployment to ${listed(harnesses)} in this project.`
                : found.harnesses?.length
                  ? "The file names no harness that you use here. Next, you choose where to deploy it."
                  : "The file leaves the harnesses open. Next, you choose where to deploy it."}
            {harnesses.length > 0 &&
              absent.length > 0 &&
              ` ${listed(absent)} ${absent.length === 1 ? "isn't" : "aren't"} set up here.`}
            {found.shared && ` ${found.group} has other things in it too.`}
          </p>
          {taken.length > 0 && (
            <p role="alert" className={alert}>
              {found.group} already has a different{" "}
              {listed(taken.map(displayName))}. Choose another collection.
            </p>
          )}
          {items.length > 0 && (
            <Section title="What it asks for" count={items.length}>
              {items.map((item) => {
                const [text, color] = states[item.state];
                return (
                  <Row key={item.kind + item.name} name={displayName(item)}>
                    <small className="min-w-0 flex-1 wrap-anywhere">
                      {kindName(item.kind)}
                      {item.from && ` from ${item.from}`}
                      {item.commit && (
                        <>
                          {" "}
                          at <code>{item.commit.slice(0, 8)}</code>
                        </>
                      )}
                    </small>
                    <span className={cn("shrink-0 text-muted", color)}>
                      {text}
                    </span>
                  </Row>
                );
              })}
            </Section>
          )}
          {found.removed.length > 0 && (
            <Section
              title={`Leaves ${found.group}, because the file no longer has it`}
            >
              {found.removed.map((item) => (
                <Row key={item.kind + item.name} name={displayName(item)}>
                  <small>{kindName(item.kind)}</small>
                </Row>
              ))}
            </Section>
          )}
          <LeftOut title="Left out" rows={out} />
          <LeftOut title="Good to know" rows={notes} />
          {found.files.length > 0 && (
            <section className="my-5" aria-label="What changes">
              <h3 className="mt-0">What changes</h3>
              <FileDifferences files={found.files} className="max-h-[55vh]" />
            </section>
          )}
          {items.some(
            ({ state }) => state === "new" || state === "updated",
          ) && <AbilityGroups groups={found.can} several />}
        </>
      )}
    </>
  );
}

function Section({
  title,
  count,
  children,
}: {
  title: string;
  count?: number;
  children: React.ReactNode;
}) {
  return (
    <section className="my-5" aria-label={title}>
      <h3 className="mt-0">
        {title}
        {count !== undefined && <em>{count}</em>}
      </h3>
      <ul className="m-0 list-none overflow-hidden rounded-xl border border-line p-0 text-sm">
        {children}
      </ul>
    </section>
  );
}

function Row({ name, children }: { name: string; children: React.ReactNode }) {
  return (
    <li className="flex items-baseline gap-4 border-b border-line px-4 py-2.25 last:border-0">
      <b className="w-52 shrink-0 font-medium wrap-anywhere text-ink">{name}</b>
      {children}
    </li>
  );
}

/** Things that stay out, or that need a word, each with the reason. */
export function LeftOut({ title, rows }: { title: string; rows: Left[] }) {
  if (!rows.length) return null;
  return (
    <Section title={title}>
      {rows.map(({ name, why }) => (
        <Row key={name + why} name={name}>
          <span className="min-w-0 flex-1 wrap-anywhere">{why}</span>
        </Row>
      ))}
    </Section>
  );
}
