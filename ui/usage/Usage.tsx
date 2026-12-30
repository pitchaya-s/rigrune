import { Pane, PaneHeading, PaneItem } from "../components/Pane";
import { PageHeader } from "../components/WorkspacePanels";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import { useVersions } from "./HarnessVersions";
import { AccountActions, AddAccount } from "./AccountActions";
import { useAccountHistory } from "./useAccountHistory";
import {
  ChartNoAxesCombined,
  Columns3,
  Layers,
  Monitor,
  RefreshCw,
  Server,
  Users,
  Wallet,
} from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { FilterMenu } from "../components/FilterMenu";
import {
  alert,
  change,
  cn,
  headerButton,
  placeholder,
  toolbar,
} from "../components/ui";
import { local, type Machine } from "../lib/hosts";
import { useStored } from "../lib/stored";
import { AccountList, labelKey, useAccountNames } from "./Accounts";
import type { useActivity } from "../library/activity";
import type { Snapshot } from "../lib/types";
import { Budgets } from "./Budgets";
import { Context } from "./Context";
import { HarnessBox } from "./HarnessBox";
import { HarnessFilter, panel } from "./UsageComponents";
import { useUsageRange } from "./UsageRange";
import { UsageSummary } from "./UsageSummary";
import {
  type Account,
  days,
  group,
  type Prices,
  type Row,
  expiresSoon,
  limitName,
  savedResets,
} from "./data";
import { scope, useReport } from "./useReport";

const pages = {
  Overview: ChartNoAxesCombined,
  Context: Layers,
  Budgets: Wallet,
};
/** One of the pages above, "Accounts", "Harnesses", or the key of an account. */
export type UsagePlace = string;
const valid = (x: unknown): x is number =>
  typeof x === "number" && Number.isFinite(x) && x >= 0;
export function Usage({
  place,
  go,
  machine,
  known,
  harnesses,
  snapshot,
  activity,
  show,
  showUnused,
}: {
  place: UsagePlace;
  go: (place: UsagePlace) => void;
  machine: Machine;
  known: Machine[];
  harnesses: string[];
  snapshot: Snapshot;
  activity: ReturnType<typeof useActivity>;
  show: (id: string) => void;
  showUnused: () => void;
}) {
  const [refresh, reload] = useState(0);
  const [now, tick] = useState(Date.now);
  useEffect(() => {
    const timer = setInterval(() => tick(Date.now()), 30000);
    return () => clearInterval(timer);
  }, []);
  const [all, toggle] = useState(false);
  const [signInAlias, setSignInAlias] = useState(machine.alias);
  const available = [local, ...known];
  const signInMachine =
    available.find((m) => m.alias === signInAlias) ?? machine;
  const machines = all ? available : [signInMachine];
  const period = useUsageRange(now);
  const usage = useReport<Row>(
    "usage",
    machines,
    refresh,
    harnesses,
    period.historyDays,
  );
  /** How each harness on one machine is signed in, and its version. */
  const expanded = place === "Harnesses";
  const versions = useVersions(signInMachine, harnesses, expanded, refresh);
  const accounts = useReport<Account>(
    "accounts",
    expanded ? [signInMachine] : machines,
    refresh,
    harnesses,
  );
  const [split, setSplit] = useState("Harness");
  const [selectedTools, setSelectedTools] = useState<string[]>([]);
  const filteredTools = selectedTools.filter((name) =>
    harnesses.includes(name),
  );
  const [limit, setLimit] = useStored("usage:budget", 0, valid);
  const [threshold, setThreshold] = useStored(
    "usage:threshold",
    80,
    (x): x is number => valid(x) && x > 0 && x <= 100,
  );
  const [prices, setPrices] = useStored<Prices>(
    "usage:prices",
    {},
    (x): x is Prices =>
      !!x &&
      typeof x === "object" &&
      Object.values(x).every(
        (p) => p && valid(p.input) && valid(p.cached) && valid(p.output),
      ),
  );
  const month = days("Month to date", now);
  const monthly = group(
    usage.items.filter((r) => month.includes(r.day)),
    () => "all",
    prices,
  )[0]?.[1];
  const budget = limit && monthly ? (monthly.cost / limit) * 100 : 0;
  const {
    identities,
    local: tools,
    forget,
  } = useAccountHistory(
    accounts.items,
    expanded || !all ? signInMachine.alias : undefined,
  );
  const names = useAccountNames();
  // An account that is gone leaves the list of all of them.
  const only = identities.find((a) => labelKey(a) === place);
  const section =
    place in pages || expanded ? place : ("Accounts" as UsagePlace);
  const signIns = section === "Accounts" || expanded;
  const warnings = identities.filter((a) =>
    a.limits?.some(
      (x) => x.percent >= threshold && (!x.reset || x.reset * 1000 > now),
    ),
  );
  // The rows in Accounts say it themselves.
  const expiring = signIns ? [] : identities.filter((a) => expiresSoon(a, now));
  const loading = usage.pending || accounts.pending;
  const refreshAll = () => {
    tick(Date.now());
    reload((n) => n + 1);
  };
  const filters = section === "Overview";
  const scopeFilter = known.length > 0 && (
    <FilterMenu
      icon={!all && signInMachine.alias ? Server : Monitor}
      label={expanded ? "Switch machine" : "Machine scope"}
      value={all && !expanded ? "*" : signInMachine.alias}
      options={[
        ...available.map((m) => ({ value: m.alias, label: scope(m) })),
        ...(expanded ? [] : [{ value: "*", label: "All machines" }]),
      ]}
      onChange={(value) => {
        toggle(value === "*");
        if (value !== "*") setSignInAlias(value);
        setSelectedTools([]);
      }}
    />
  );
  const header = (bar?: ReactNode, buttons?: ReactNode) => (
    <PageHeader
      scrolls
      title={
        only
          ? names.name(only)
          : section === "Accounts"
            ? "All accounts"
            : section
      }
      icon={
        only && <HarnessLogo name={only.title} className="size-5 shrink-0" />
      }
      below={bar && <div className={toolbar}>{bar}</div>}
    >
      <button
        className={headerButton}
        title="Refresh"
        aria-label="Refresh"
        disabled={loading}
        onClick={refreshAll}
      >
        <RefreshCw className={loading ? "animate-spin" : ""} />
      </button>
      {buttons}
      {signIns && <AddAccount />}
    </PageHeader>
  );
  const notes = (
    <>
      {[...usage.errors, ...accounts.errors].map((e, i) => (
        <p key={i} role="alert" className={alert}>
          {e}
        </p>
      ))}
      {warnings.length > 0 && (
        <p className={alert} role="status">
          At least {threshold}% of a quota window is used for{" "}
          {warnings
            .map(
              (a) =>
                a.tool +
                " on " +
                a.hosts.map((host) => host || "this computer").join(" and "),
            )
            .join(", ")}
          .
        </p>
      )}
      {expiring.map((a) => (
        <p
          key={JSON.stringify([a.tool, a.name, a.hosts])}
          className={cn(alert, "flex items-center justify-between gap-3")}
          role="status"
        >
          {a.tool} has {savedResets(a, now)}.
          <button className="-my-1 text-inherit" onClick={() => go("Accounts")}>
            Show accounts
          </button>
        </p>
      ))}
      {budget >= threshold && (
        <p className={alert} role="status">
          {Math.floor(budget)}% of the monthly cost budget used for priced
          activity.
        </p>
      )}
    </>
  );
  /** The limit that runs out last, or the fullest one. */
  const quota = (a: (typeof identities)[number]) => {
    const limits = a.limits ?? [];
    const v =
      limits.find((v) => v.minutes === 10080) ??
      [...limits].sort((a, b) => b.percent - a.percent)[0];
    return (
      v && (
        <span
          className={cn(v.percent >= threshold && "font-medium text-warn")}
          title={`${v.percent}% of the ${(limitName(v) || "").toLowerCase()} limit is used`.replace(
            /  /,
            " ",
          )}
        >
          {v.percent}%
        </span>
      )
    );
  };
  return (
    <>
      <Pane title="Usage">
        {Object.entries(pages).map(([name, Icon]) => (
          <PaneItem
            key={name}
            icon={<Icon />}
            label={name}
            current={place === name}
            onClick={() => go(name)}
          />
        ))}
        <PaneItem
          icon={<Columns3 />}
          label="Harnesses"
          title="Who each harness is signed in as, and its version"
          current={expanded}
          onClick={() => go("Harnesses")}
        />
        <PaneHeading>Accounts</PaneHeading>
        <PaneItem
          icon={<Users />}
          label="All accounts"
          current={section === "Accounts" && !only}
          onClick={() => go("Accounts")}
        />
        {identities.map((a) => (
          <PaneItem
            key={labelKey(a)}
            icon={<HarnessLogo name={a.title} />}
            label={names.name(a)}
            title={a.title}
            count={quota(a)}
            current={a === only}
            onClick={() => go(labelKey(a))}
          />
        ))}
      </Pane>
      {section === "Context" ? (
        <Context
          snapshot={snapshot}
          activity={activity}
          show={show}
          showUnused={showUnused}
        />
      ) : (
        <AccountActions
          machine={signInMachine}
          tools={signIns ? tools : []}
          refresh={refreshAll}
          forget={forget}
          key={JSON.stringify([section, signInMachine.alias, all])}
        >
          {section === "Accounts"
            ? null
            : header(
                (scopeFilter || filters) && (
                  <div className="-ml-2.25 flex flex-wrap items-center gap-1">
                    {scopeFilter}
                    {filters && (
                      <HarnessFilter
                        harnesses={harnesses}
                        value={filteredTools}
                        onChange={setSelectedTools}
                      />
                    )}
                    {filters && period.controls}
                  </div>
                ),
                expanded && versions.control,
              )}
          {section !== "Accounts" && notes}
          {filters &&
            (period.error ? (
              <p role="alert" className={alert}>
                {period.error}
              </p>
            ) : usage.pending ? (
              <p role="status" className={change}>
                Reading usage records…
              </p>
            ) : (
              <UsageSummary
                items={usage.items}
                dates={period.dates}
                harnesses={filteredTools}
                prices={prices}
                split={split}
                setSplit={setSplit}
              />
            ))}
          {filters && usage.items.length > 0 && (
            <p className="text-xs text-muted">
              Days are in UTC. Input counts cache reads, and output counts
              reasoning. Totals cover every account on the selected machines and
              leave out sessions without usage records.
            </p>
          )}
          {section === "Accounts" &&
            (accounts.pending && !identities.length ? (
              <>
                {header()}
                {notes}
                <p role="status">Checking accounts…</p>
              </>
            ) : (
              <AccountList
                names={names}
                only={only && labelKey(only)}
                header={(bar) => (
                  <>
                    {header(
                      (bar || scopeFilter) && (
                        <>
                          {scopeFilter}
                          {bar}
                        </>
                      ),
                    )}
                    {notes}
                    {accounts.pending && (
                      <p role="status">Checking accounts…</p>
                    )}
                  </>
                )}
                machines={machines}
                refresh={refresh}
                pending={accounts.pending}
                items={identities}
                threshold={threshold}
                now={now}
                harnesses={harnesses}
              />
            ))}
          {expanded && (
            <>
              {signInMachine.alias &&
                !accounts.pending &&
                accounts.items.length > 0 &&
                !tools.length && (
                  <p className="text-sm text-muted">
                    Manage sign-ins directly on {signInMachine.alias}.
                  </p>
                )}
              {versions.error && (
                <p role="alert" className={alert}>
                  {versions.error}
                </p>
              )}
              {accounts.pending && <p role="status">Checking accounts…</p>}
              {accounts.items.length ? (
                <ul
                  aria-label="Harness details"
                  className="m-0 grid list-none gap-3 p-0"
                >
                  {accounts.items.map((a) => (
                    <li
                      key={JSON.stringify([a.host, a.tool, a.name, a.plan])}
                      className={cn(panel, "@container")}
                    >
                      <HarnessBox
                        a={a}
                        version={versions.badge(a.tool)}
                        identities={identities}
                        threshold={threshold}
                        now={now}
                      />
                    </li>
                  ))}
                </ul>
              ) : (
                !accounts.pending && (
                  <p className={placeholder}>
                    No supported CLIs detected for the harnesses enabled in
                    Settings.
                  </p>
                )
              )}
            </>
          )}
        </AccountActions>
      )}
      {section === "Budgets" && (
        <Budgets
          items={usage.items}
          limit={limit}
          setLimit={setLimit}
          threshold={threshold}
          setThreshold={setThreshold}
          prices={prices}
          setPrices={setPrices}
          monthly={monthly}
          budget={budget}
        />
      )}
    </>
  );
}
