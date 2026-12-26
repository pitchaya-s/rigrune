import { WorkspaceBar } from "../components/WorkspacePanels";
import { useVersions } from "./HarnessVersions";
import { AccountActions, AddAccount } from "./AccountActions";
import { useAccountHistory } from "./useAccountHistory";
import {
  ChartNoAxesCombined,
  Layers,
  Monitor,
  RefreshCw,
  Users,
  Wallet,
} from "lucide-react";
import { useEffect, useState } from "react";
import { SelectField } from "../components/FilterMenu";
import { SwitchButton } from "../components/SwitchButton";
import { alert, change, cn, line, placeholder, tab } from "../components/ui";
import { local, type Machine } from "../lib/hosts";
import { useStored } from "../lib/stored";
import { AccountList } from "./Accounts";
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
  savedResets,
} from "./data";
import { scope, useReport } from "./useReport";

const sections = ["Usage", "Context", "Accounts", "Budgets"];
const icons = [ChartNoAxesCombined, Layers, Users, Wallet];
const valid = (x: unknown): x is number =>
  typeof x === "number" && Number.isFinite(x) && x >= 0;
export function Usage({
  machine,
  known,
  harnesses,
  snapshot,
  activity,
  show,
  showUnused,
}: {
  machine: Machine;
  known: Machine[];
  harnesses: string[];
  snapshot: Snapshot;
  activity: ReturnType<typeof useActivity>;
  show: (id: string) => void;
  showUnused: () => void;
}) {
  const [section, select] = useState("Usage");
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
  const [details, setDetails] = useStored(
    "accounts:details",
    false,
    (x): x is boolean => typeof x === "boolean",
  );
  const expanded = section === "Accounts" && details;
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
  const warnings = identities.filter((a) =>
    a.limits?.some(
      (x) => x.percent >= threshold && (!x.reset || x.reset * 1000 > now),
    ),
  );
  // The rows in Accounts say it themselves.
  const expiring =
    section === "Accounts" ? [] : identities.filter((a) => expiresSoon(a, now));
  const loading = usage.pending || accounts.pending;
  const refreshAll = () => {
    tick(Date.now());
    reload((n) => n + 1);
  };
  const filters = section === "Usage";
  return (
    <>
      <WorkspaceBar title="Usage &amp; accounts">
        {sections.map((name, i) => {
          const Icon = icons[i];
          return (
            <button
              key={name}
              className={tab}
              aria-pressed={name === section}
              onClick={() => select(name)}
            >
              <Icon />
              {name}
            </button>
          );
        })}
        {section !== "Context" && (
          <button
            className="-mr-2 ml-auto text-muted hover:text-ink"
            title="Refresh"
            aria-label="Refresh"
            disabled={loading}
            onClick={refreshAll}
          >
            <RefreshCw className={loading ? "animate-spin" : ""} />
          </button>
        )}
      </WorkspaceBar>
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
          tools={section === "Accounts" ? tools : []}
          refresh={refreshAll}
          forget={forget}
          key={JSON.stringify([section, signInMachine.alias, expanded, all])}
        >
          <div
            className={cn(
              line,
              "mb-5 flex-wrap empty:hidden",
              filters && "justify-start gap-2",
            )}
          >
            {known.length > 0 && (
              <SelectField
                label={expanded ? "Switch machine" : "Machine scope"}
                className="w-44"
                value={all && !expanded ? "*" : signInMachine.alias}
                options={[
                  ...available.map((m) => ({
                    value: m.alias,
                    label: scope(m),
                    icon:
                      filters && !m.alias ? <Monitor aria-hidden /> : undefined,
                  })),
                  ...(expanded ? [] : [{ value: "*", label: "All machines" }]),
                ]}
                onChange={(value) => {
                  toggle(value === "*");
                  if (value !== "*") setSignInAlias(value);
                  setSelectedTools([]);
                }}
              />
            )}
            {section === "Accounts" && (
              <label className="flex cursor-pointer items-center gap-2 text-sm font-medium">
                <SwitchButton
                  title="Show harness details"
                  on={details}
                  set={setDetails}
                />
                Show harness details
              </label>
            )}
            {filters && (
              <HarnessFilter
                label="Harness filter"
                harnesses={harnesses}
                value={filteredTools}
                onChange={setSelectedTools}
              />
            )}
            {filters && period.controls}
            {section === "Accounts" && (
              <div className="ml-auto flex flex-wrap gap-2">
                {expanded && versions.control}
                <AddAccount />
              </div>
            )}
          </div>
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
                    a.hosts
                      .map((host) => host || "this computer")
                      .join(" and "),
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
              {a.tool} has {savedResets(a)}.
              <button
                className="-my-1 text-inherit"
                onClick={() => select("Accounts")}
              >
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
          {section === "Accounts" && (
            <>
              {expanded &&
                signInMachine.alias &&
                !accounts.pending &&
                accounts.items.length > 0 &&
                !tools.length && (
                  <p className="text-sm text-muted">
                    Manage sign-ins directly on {signInMachine.alias}.
                  </p>
                )}
              {expanded && versions.error && (
                <p role="alert" className={alert}>
                  {versions.error}
                </p>
              )}
              {accounts.pending && <p role="status">Checking accounts…</p>}
              {accounts.pending &&
              !(details ? accounts.items : identities)
                .length ? null : !details ? (
                <AccountList
                  machines={machines}
                  refresh={refresh}
                  pending={accounts.pending}
                  items={identities}
                  threshold={threshold}
                  now={now}
                  harnesses={harnesses}
                />
              ) : accounts.items.length ? (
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
                <p className={placeholder}>
                  No supported CLIs detected for the harnesses enabled in
                  Settings.
                </p>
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
