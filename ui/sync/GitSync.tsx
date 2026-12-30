import { GitBranch, RefreshCw, Settings2, Unplug } from "lucide-react";
import { useEffect, useState } from "react";
import { MenuButton } from "../components/ContextMenu";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import { Prose } from "../components/Prose";
import { alert, change, cn, empty, outline, primary } from "../components/ui";
import { call, checkSnapshot } from "../lib/hosts";
import type { Difference } from "../lib/types";
import { useNow } from "../lib/now";
import { when } from "../lib/when";
import { ConnectRepository } from "./ConnectRepository";
import { GitReview, LeftOut } from "./GitReview";
import { going } from "./hold";
import {
  counted,
  named,
  type Hold,
  type Picks,
  type Repository,
  type Suggested,
  type SyncPlan,
  type SyncResult,
} from "./git";
import type { Row, Station } from "../deploy/stations";
import { card, lead } from "../deploy/styles";
import { refresh, waiting } from "../deploy/updates";

type Props = {
  station: Station;
  /** Whether the page is open. It keeps its state while another one is. */
  shown: boolean;
  enabled: (harness: string) => boolean;
  /** The Connect button sits in the page's header. */
  connecting: boolean;
  setConnecting: (open: boolean) => void;
  /** Whether the list is on screen, with room for another repository. */
  setListed: (listed: boolean) => void;
  setBusy: (busy: boolean) => void;
  changed: (station: Station) => void;
  /** Review these deployments on the Deploy page. */
  deploy: (rows: Row[]) => void;
  /** Look at the config and what differs from it. */
  configure: () => void;
};
type Review = { repository: Repository; plan: SyncPlan; picks: Picks };

function what({ all, collections, send, memory, config }: Repository) {
  const names = all ? "All collections" : named(collections);
  const more = named(
    [memory ? "notes" : "", config ? "config" : ""].filter(Boolean),
  );
  const extra = more && `, with ${more}`;
  if (!send) return (names ? `Gets ${names}` : "Only gets changes") + extra;
  if (!names) return more ? `Only ${more}` : "No collections yet";
  return names + extra;
}

export function GitSync({
  station,
  shown,
  enabled,
  connecting,
  setConnecting,
  setListed,
  setBusy,
  changed,
  deploy,
  configure,
}: Props) {
  const { machine, data } = station;
  const now = useNow();
  const [all, setAll] = useState<Repository[]>();
  // Deployments the last sync suggests. Unset before the first one.
  const [suggested, setSuggested] = useState<Suggested[]>();
  const [editing, setEditing] = useState<Repository>();
  const [review, setReview] = useState<Review>();
  const [idle, setIdle] = useState<SyncPlan>();
  const [progress, setProgress] = useState("");
  const [error, setError] = useState("");
  const [done, setDone] = useState("");
  // A new version of the config is here, and no harness has it yet.
  const [arrived, setArrived] = useState(false);
  const sync = <T,>(operation: string, payload: object = {}) =>
    call<T>(machine, { action: "sync", operation, ...payload });
  async function run(doing: string, work: () => Promise<void>) {
    setBusy(true);
    setProgress(doing);
    setError("");
    setDone("");
    setArrived(false);
    setIdle(undefined);
    try {
      await work();
    } catch (e) {
      setError(String(e));
    } finally {
      setProgress("");
      setBusy(false);
    }
  }
  const listed = !review && !!all?.length;
  useEffect(() => {
    setListed(listed);
    return () => setListed(false);
  }, [listed]);
  useEffect(() => {
    if (!shown) return;
    let active = true;
    sync<{ repositories: Repository[] }>("list")
      .then(({ repositories }) => active && setAll(repositories))
      .catch((e) => {
        if (!active) return;
        setAll([]);
        setError(String(e));
      });
    return () => {
      active = false;
    };
  }, [machine.alias, shown]);

  const check = (repository: Repository, picks: Picks = {}) =>
    run(`Checking ${repository.name}…`, async () => {
      setSuggested(undefined);
      const plan = await sync<SyncPlan>("check", {
        url: repository.url,
        choices: picks,
      });
      setAll(plan.repositories);
      if (plan.upToDate) {
        setReview(undefined);
        setIdle(plan);
        setDone(
          plan.new &&
            !repository.all &&
            !repository.memory &&
            !repository.config &&
            !repository.collections.length
            ? `${repository.name} is empty. Choose the collections to send under Change what syncs.`
            : `${repository.name} is up to date.`,
        );
      } else setReview({ repository, plan, picks });
    });
  const apply = ({ repository, plan, picks }: Review, hold?: Hold) =>
    run(`Syncing with ${repository.name}…`, async () => {
      const result = await sync<SyncResult>("apply", {
        url: repository.url,
        choices: picks,
        review: plan.review,
        ...(plan.hold && { hold }),
      });
      changed({ machine, data: checkSnapshot(result.snapshot) });
      setAll(result.repositories);
      setReview(undefined);
      setSuggested(result.suggested);
      if (result.problem)
        throw `This computer has the repository's changes, but yours didn't get there. ${result.problem}`;
      const came = going(plan.incoming, result.hold?.incoming ?? []);
      setArrived(came.some((row) => row.kind === "Config"));
      const got = came.length;
      const sent = going(plan.outgoing, result.hold?.outgoing ?? []).length;
      setDone(
        got && sent
          ? `Got ${counted(got, "change")} and sent ${sent}.`
          : got
            ? `Got ${counted(got, "change")}.`
            : sent
              ? `Sent ${counted(sent, "change")}.`
              : "Everything new is on hold.",
      );
    });

  const message = (
    <>
      {error && (
        <p role="alert" className={alert}>
          <Prose>{error}</Prose>
        </p>
      )}
      {(progress || done) && (
        <p
          role="status"
          className={cn(change, "flex items-center gap-2.25 text-sm")}
        >
          {progress && (
            <RefreshCw className="size-3.75 animate-spin text-purple" />
          )}
          {progress || done}
        </p>
      )}
    </>
  );
  if (review)
    return (
      <>
        {message}
        <GitReview
          key={review.plan.review}
          {...review}
          shown={{ catalog: data.catalog, home: data.home }}
          look={(list, key) =>
            sync<{ files: Difference[] }>("files", {
              url: review.repository.url,
              review: review.plan.review,
              list,
              key,
            }).then(({ files }) => files)
          }
          back={() => {
            setReview(undefined);
            setError("");
          }}
          settle={(picks) => void check(review.repository, picks)}
          apply={(hold) => void apply(review, hold)}
        />
      </>
    );
  if (!all) return message;

  const dialog = (connecting || editing) && (
    <ConnectRepository
      machine={machine}
      catalog={data.catalog}
      repository={editing}
      taken={
        new Map(
          all
            .filter((r) => r.url !== editing?.url)
            .flatMap((r) => r.collections.map((name) => [name, r.name])),
        )
      }
      noted={all.find((r) => r.memory && r.url !== editing?.url)?.name}
      configured={all.find((r) => r.config && r.url !== editing?.url)?.name}
      connected={(url, repositories) => {
        setAll(repositories);
        void check(repositories.find((r) => r.url === url)!);
      }}
      close={() => {
        setConnecting(false);
        setEditing(undefined);
      }}
    />
  );
  if (!all.length)
    return (
      <>
        {message}
        <div className={cn(empty, "max-w-[430px]")}>
          <GitBranch />
          <h2>The same setup on every computer</h2>
          <p>
            Keep your collections in a private Git repository. Other computers
            get them from there, and edits travel both ways.
          </p>
          <button className={primary} onClick={() => setConnecting(true)}>
            Connect repository
          </button>
        </div>
        {dialog}
      </>
    );

  // Harnesses hidden in Settings stay out of it, as on the Deploy tab.
  const wanted = new Map<string, string[]>();
  for (const { group, harness } of suggested ?? [])
    if (
      enabled(harness) &&
      data.catalog.groups.includes(group) &&
      !data.assignments.some(
        ({ target: t }) =>
          t.group === group && t.harness === harness && !t.project,
      )
    )
      wanted.set(group, [...(wanted.get(group) ?? []), harness]);
  const updates = suggested
    ? waiting(data, enabled).map((a) => refresh(station, a))
    : [];
  return (
    <>
      {message}
      {updates.length > 0 && (
        <section
          className={cn(card, "flex flex-wrap items-center gap-x-3 gap-y-2")}
          aria-label="Deployments to update"
        >
          <p className="m-0 min-w-60 flex-1">
            {counted(updates.length, "deployment")} on this computer{" "}
            {updates.length === 1 ? "needs" : "need"} an update to match.
          </p>
          <button className={outline} onClick={() => deploy(updates)}>
            Review {updates.length === 1 ? "update" : "updates"}
          </button>
        </section>
      )}
      {arrived && (
        <section
          className={cn(card, "flex flex-wrap items-center gap-x-3 gap-y-2")}
          aria-label="Config to write"
        >
          <p className="m-0 min-w-60 flex-1">
            The config changed. Your harnesses don't have it yet.
          </p>
          <button className={outline} onClick={configure}>
            Open config
          </button>
        </section>
      )}
      {[...wanted].map(([group, harnesses]) => (
        <section
          key={group}
          aria-label={`Deploy ${group}`}
          className={cn(card, "flex flex-wrap items-center gap-x-3 gap-y-2")}
        >
          <div className="min-w-60 flex-1">
            <p className="m-0">
              <b className="font-medium">{group}</b> is in {named(harnesses)} on
              another computer.
            </p>
            <div className="mt-1.5 flex gap-2">
              {harnesses.map((name) => (
                <HarnessLogo key={name} name={name} className="size-4" />
              ))}
            </div>
          </div>
          <button
            className={outline}
            onClick={() =>
              deploy(
                harnesses.map((harness) => ({
                  station,
                  target: { group, harness, project: null },
                  action: "enable",
                  adopt: false,
                })),
              )
            }
          >
            Deploy here too
          </button>
        </section>
      ))}
      <p
        className={cn(
          lead,
          (updates.length || wanted.size || arrived) && "mt-4",
        )}
      >
        Sync when you want the latest. You see each change first, and nothing is
        deployed until you say so.
      </p>
      {all.map((repository) => (
        <section
          key={repository.url}
          aria-label={repository.name}
          className="flex flex-wrap items-center gap-x-3 gap-y-2 border-t border-hairline py-3.5"
        >
          <GitBranch className="self-start text-muted" />
          <div className="min-w-60 flex-1">
            <h2 className="text-sm">{repository.name}</h2>
            <p className="m-0">
              {what(repository)}.{" "}
              {repository.synced
                ? `Synced ${when(repository.synced, now)}.`
                : "Not synced yet."}
              {!!repository.waiting &&
                ` ${counted(repository.waiting, "change")} on hold.`}
            </p>
          </div>
          <div className="flex items-center gap-2">
            <button
              className={cn(outline, "min-h-8 text-xs")}
              onClick={() => void check(repository)}
            >
              <RefreshCw className="size-3.75" />
              Sync
            </button>
            <MenuButton
              label={"More actions for " + repository.name}
              menu={"Actions for " + repository.name}
              items={[
                {
                  label: "Change what syncs…",
                  icon: <Settings2 />,
                  onSelect: () => setEditing(repository),
                },
                {
                  label: "Disconnect",
                  icon: <Unplug />,
                  danger: true,
                  onSelect: () =>
                    void run(`Disconnecting ${repository.name}…`, async () => {
                      const left = await sync<{ repositories: Repository[] }>(
                        "disconnect",
                        { url: repository.url },
                      );
                      setAll(left.repositories);
                      setSuggested(undefined);
                      setDone(
                        `Disconnected ${repository.name}. Your collections stay here and in the repository.`,
                      );
                    }),
                },
              ]}
              end
            />
          </div>
        </section>
      ))}
      {idle && (
        <>
          <LeftOut
            title="Stays on this computer"
            rows={idle.held}
            catalog={data.catalog}
          />
          <LeftOut
            title="Can't be read in the repository"
            rows={idle.skipped}
            catalog={data.catalog}
          />
        </>
      )}
      {dialog}
    </>
  );
}
