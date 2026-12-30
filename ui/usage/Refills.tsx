import { useEffect, useState } from "react";
import { Dialog, DialogActions } from "../components/Dialog";
import { PageLink } from "../components/PageLink";
import { alert, cn, eyebrow, primary } from "../components/ui";
import { call, type Machine } from "../lib/hosts";
import { useNow } from "../lib/now";
import { when } from "../lib/when";
import { duration, limitName, type AccountRowData, type Refill } from "./data";
import { useReport } from "./useReport";

/** Rows to show at first. */
const few = 8;
const sentence = (text: string) => text.charAt(0).toUpperCase() + text.slice(1);

/** How the limits of every account refilled before. */
export function useRefills(
  machines: Machine[],
  refresh: number,
  harnesses: string[],
  /** Each account that comes in adds to the history, so read it again then. */
  pending: boolean,
) {
  const report = useReport<Refill>(
    "resets",
    machines,
    refresh * 2 + (pending ? 0 : 1),
    harnesses,
  );
  const [found, keep] = useState<{ items: Refill[]; errors: string[] }>();
  useEffect(() => {
    if (!report.pending) keep({ items: report.items, errors: report.errors });
  }, [report.pending, report.items, report.errors]);
  return found;
}
export type Refills = ReturnType<typeof useRefills>;

/** The refills of one account, the latest first. */
function refillsOf(a: AccountRowData, items: Refill[]) {
  const name = a.name?.trim().toLowerCase();
  return (
    items
      .filter(
        (row) =>
          row.tool === a.tool &&
          a.hosts.includes(row.host) &&
          // Logs don't name an account, so theirs go to the one in use.
          (row.account ? row.account === name : !a.inactive),
      )
      .sort((x, y) => y.at - x.at)
      // Two computers with the same account saw the same refill.
      .filter(
        (row, i, all) =>
          !all
            .slice(0, i)
            .some(
              (other) =>
                other.host !== row.host &&
                other.kind === row.kind &&
                Math.abs(other.at - row.at) <= 900,
            ),
      )
  );
}

const outcomes = {
  due: "On time",
  early: "",
  used: "Saved reset used",
  expired: "Saved reset expired",
};
const grid =
  "grid min-h-8.5 grid-cols-[minmax(0,1.3fr)_minmax(0,1fr)_minmax(0,1.3fr)_minmax(0,1fr)] items-center gap-3 border-b border-hairline text-sm";

export function RefillHistory({
  a,
  refills,
  now,
}: {
  a: AccountRowData;
  refills: NonNullable<Refills>;
  now: number;
}) {
  const [older, showOlder] = useState(false);
  const [problem, setProblem] = useState("");
  const rows = refillsOf(a, refills.items);
  const shown = older ? rows : rows.slice(0, few);
  const unnamed = rows.some((row) => !row.account);
  return (
    <div className="mt-3">
      {refills.errors.map((e) => (
        <p key={e} role="alert" className={alert}>
          {e}
        </p>
      ))}
      {problem && (
        <p role="alert" className={alert}>
          {problem}
        </p>
      )}
      {a.tool === "Claude Code" && !a.resets && (
        <p className="mt-0 mb-2 text-sm text-muted">
          Claude Code doesn’t say whether you have a saved reset.{" "}
          <ClaudeUsage failed={setProblem}>Check on claude.ai</ClaudeUsage>
        </p>
      )}
      {!rows.length ? (
        <p className="m-0 text-sm text-muted">
          Nothing yet. RigRune notes when a limit refills each time it reads
          your accounts.
        </p>
      ) : (
        <>
          <div role="table" aria-label={`Reset history of ${a.tool}`}>
            <div role="row" className={cn(grid, eyebrow, "border-line")}>
              {["Refilled", "Limit", "How", "Left unused"].map((name) => (
                <span role="columnheader" key={name}>
                  {name}
                </span>
              ))}
            </div>
            <div role="rowgroup">
              {shown.map((row, i) => (
                <div role="row" key={i} className={grid}>
                  <span role="cell" className="truncate">
                    {sentence(when(row.at, new Date(now)))}
                  </span>
                  <span role="cell" className="truncate">
                    {row.limits.map(limitName).join(", ")}
                  </span>
                  <span
                    role="cell"
                    className={row.kind === "due" ? "text-muted" : ""}
                  >
                    {outcomes[row.kind] ||
                      duration(Math.max(1, Math.round((row.early ?? 0) / 60))) +
                        " early"}
                  </span>
                  <span role="cell" className="tabular-nums">
                    {row.limits[0] && Math.round(row.limits[0].unused) + "%"}
                  </span>
                </div>
              ))}
            </div>
          </div>
          {rows.length > shown.length && (
            <button
              className="mt-1.5 -ml-2 min-h-7 text-sm text-muted"
              onClick={() => showOlder(true)}
            >
              Show {rows.length - shown.length} older
            </button>
          )}
          {unnamed && (
            <p className="mt-2 mb-0 text-xs text-muted">
              This comes from {a.tool}’s logs, which don’t name the account.
              Another account’s limit can look like an early refill.
            </p>
          )}
        </>
      )}
    </div>
  );
}

export function ClaudeUsage({
  failed,
  children,
}: {
  failed: (problem: string) => void;
  children: string;
}) {
  return (
    <PageLink
      url="https://claude.ai/settings/usage"
      className="inline-flex items-center gap-1 text-purple no-underline hover:underline [&_svg]:size-3.5"
      failed={failed}
    >
      {children}
    </PageLink>
  );
}

export function UseReset({
  account: a,
  name,
  machine,
  close,
  used,
}: {
  account: AccountRowData;
  name: string;
  machine: Machine;
  /** After a try that failed, the limits may have changed all the same. */
  close: (tried: boolean) => void;
  used: (text: string) => void;
}) {
  const [busy, setBusy] = useState(false);
  const now = useNow();
  const [error, setError] = useState("");
  const count = a.resets?.count ?? 0;
  const expires = a.resets?.items?.[0]?.expires;
  async function run() {
    setBusy(true);
    setError("");
    try {
      const { outcome, left } = await call<{ outcome: string; left: number }>(
        machine,
        {
          action: "accountaction",
          provider: a.tool,
          operation: "use-reset",
          email: a.name,
        },
      );
      const rest = left === 1 ? "1 saved reset is" : left + " saved resets are";
      used(
        (outcome === "earlier"
          ? "The try before this one worked after all, so this one used no reset."
          : `Your ${a.tool} limits are refilled.`) + ` ${rest} left.`,
      );
    } catch (e) {
      setError(String(e));
      setBusy(false);
    }
  }
  return (
    <Dialog
      title={`Use a saved ${a.tool} reset`}
      busy={busy}
      close={() => close(!!error)}
    >
      <p className="mb-3 break-all font-medium">
        {name}
        {machine.alias && (
          <span className="font-normal text-muted"> on {machine.alias}</span>
        )}
      </p>
      {!!a.limits?.length && (
        <ul className="m-0 mb-4 list-none p-0 text-sm">
          {a.limits.map((v, i) => (
            <li key={i} className="flex justify-between py-1">
              <span>{limitName(v)} limit</span>
              <span className="tabular-nums">
                {Math.round(v.percent)}% used
              </span>
            </li>
          ))}
        </ul>
      )}
      <p>
        This refills the limits of your plan now
        {a.limits?.some((v) => v.minutes === 10080) &&
          ", and a new week starts today"}
        .{" "}
        {expires
          ? `${count > 1 ? "It uses the reset that expires first" : "The reset expires"}${count > 1 ? "," : ""} ${when(expires, now)}.`
          : ""}{" "}
        You can’t take it back.
      </p>
      {error && (
        <p role="alert" className={alert}>
          {error}
        </p>
      )}
      <DialogActions cancel={() => close(!!error)} busy={busy}>
        <button className={primary} disabled={busy} onClick={() => void run()}>
          {busy ? "Using reset…" : "Use reset"}
        </button>
      </DialogActions>
    </Dialog>
  );
}
