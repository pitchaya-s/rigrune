import { storeDevice } from "../lib/devicePreferences";
import { AccountButtons, useAccountActions } from "./AccountActions";
import { ArrowDownWideNarrow, ChevronRight, Pencil, Users } from "lucide-react";
import { useState, type ReactNode } from "react";
import { Filter, FilterMenu } from "../components/FilterMenu";
import { SearchBox } from "../components/SearchBox";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import {
  cn,
  empty,
  outline,
  placeholder,
  primary,
  state,
} from "../components/ui";
import type { Machine } from "../lib/hosts";
import { expiresSoon, savedResets, type AccountRowData } from "./data";
import {
  ClaudeUsage,
  RefillHistory,
  type Refills,
  UseReset,
  useRefills,
} from "./Refills";
import { HarnessFilter, Limits } from "./UsageComponents";

export function labelKey(a: AccountRowData, legacy = false) {
  const name = a.name?.trim().toLowerCase();
  return name && !legacy
    ? "account:identity-label:" +
        JSON.stringify([a.tool, name, a.plan?.toLowerCase()])
    : "account:label:" + JSON.stringify([a.host, a.tool, a.name]);
}
/** Plans as providers report them, such as "pro" or "max_20x", for display. */
const planName = (plan: string) =>
  plan.charAt(0).toUpperCase() + plan.slice(1).replace(/_/g, " ");
function savedLabel(a: AccountRowData) {
  try {
    const value = JSON.parse(
      localStorage.getItem(labelKey(a)) ??
        localStorage.getItem(labelKey({ ...a, plan: undefined })) ??
        localStorage.getItem(labelKey(a, true)) ??
        '""',
    );
    return typeof value === "string" ? value : "";
  } catch {
    return "";
  }
}
/** What people call their accounts, which only this computer knows. */
export function useAccountNames() {
  const [labels, setLabels] = useState<Record<string, string>>({});
  const label = (a: AccountRowData) => labels[labelKey(a)] ?? savedLabel(a);
  return {
    label,
    name: (a: AccountRowData) => label(a) || a.name || a.method || a.title,
    rename(a: AccountRowData, value: string) {
      const key = labelKey(a);
      setLabels((old) => ({ ...old, [key]: value }));
      try {
        storeDevice(key, value);
      } catch {
        /* Retain the label in this view. */
      }
    },
  };
}
export function AccountList({
  names: { label, name, rename },
  only,
  header,
  machines,
  refresh,
  pending,
  items: every,
  now,
  threshold,
  harnesses,
}: {
  names: ReturnType<typeof useAccountNames>;
  /** The one account to show, chosen in the sidebar. */
  only?: string;
  /** Draws the header with the filters of the list in it. */
  header: (filters?: ReactNode) => ReactNode;
  machines: Machine[];
  refresh: number;
  /** More accounts are coming in. */
  pending: boolean;
  items: AccountRowData[];
  now: number;
  threshold: number;
  harnesses: string[];
}) {
  const refills = useRefills(machines, refresh, harnesses, pending);
  const [using, use] = useState<AccountRowData>();
  const { update } = useAccountActions();
  const items = only ? every.filter((a) => labelKey(a) === only) : every;
  const [query, setQuery] = useState("");
  const [status, setStatus] = useState("");
  const [selected, setSelected] = useState<string[]>([]);
  const tools = selected.filter((name) => harnesses.includes(name));
  const [order, setOrder] = useState("Default order");
  const quota = (a: AccountRowData) =>
    Math.max(-1, ...(a.limits ?? []).map((v) => v.percent));
  const reset = (a: AccountRowData) =>
    Math.min(
      Infinity,
      ...(a.limits ?? []).flatMap((v) =>
        v.reset && v.reset * 1000 > now ? [v.reset] : [],
      ),
    );
  const search = query.trim().toLowerCase();
  const visible = items.filter((a) => {
    if (only) return true;
    if (tools.length && !tools.some((name) => a.harnesses.includes(name)))
      return false;
    if (status === "Active" && !a.activeHarnesses.length) return false;
    if (status === "Saved only" && a.activeHarnesses.length) return false;
    if (status === "With quota" && !a.limits?.length) return false;
    return [name(a), a.name, a.title, a.plan, ...a.harnesses].some((v) =>
      v?.toLowerCase().includes(search),
    );
  });
  if (order === "Name A–Z")
    visible.sort((a, b) => name(a).localeCompare(name(b)));
  if (order === "Provider A–Z")
    visible.sort((a, b) => a.title.localeCompare(b.title));
  if (order === "Highest usage") visible.sort((a, b) => quota(b) - quota(a));
  if (order === "Next reset") visible.sort((a, b) => reset(a) - reset(b));
  function clear() {
    setQuery("");
    setStatus("");
    setSelected([]);
  }
  if (!items.length)
    return (
      <>
        {header()}
        <div className={empty}>
          <Users />
          <h2>No accounts found</h2>
          <p>
            Sign in to one of your harnesses, then refresh to see its plan and
            quota here.
          </p>
        </div>
      </>
    );
  return (
    <>
      {header(
        !only && (
          <>
            <SearchBox
              label="Search accounts"
              value={query}
              onChange={setQuery}
            />
            <HarnessFilter
              harnesses={harnesses}
              value={tools}
              onChange={setSelected}
            />
            <Filter
              name="Status"
              label="Filter by status"
              options={[
                { value: "", label: "All statuses" },
                ...["Active", "Saved only", "With quota"].map((value) => ({
                  value,
                  label: value,
                })),
              ]}
              value={status}
              onChange={setStatus}
            />
            {(tools.length > 0 || query || status) && (
              <button className="text-sm text-purple" onClick={clear}>
                Clear filters
              </button>
            )}
            <div className="ml-auto">
              <FilterMenu
                icon={ArrowDownWideNarrow}
                label="Sort accounts"
                options={[
                  "Default order",
                  "Name A–Z",
                  "Provider A–Z",
                  "Highest usage",
                  "Next reset",
                ].map((value) => ({ value, label: value }))}
                value={order}
                onChange={setOrder}
              />
            </div>
          </>
        ),
      )}
      {visible.length ? (
        <ul
          aria-label="Accounts"
          className="m-0 list-none overflow-hidden rounded-xl border border-line p-0"
        >
          {visible.map((a) => (
            <li
              key={labelKey(a) + !!only}
              className="@container min-w-0 border-line px-5 py-4 not-first:border-t"
            >
              <AccountRow
                a={a}
                threshold={threshold}
                now={now}
                refills={refills}
                useReset={() => use(a)}
                label={label(a)}
                onSave={(value) => rename(a, value)}
                history={!!only}
              />
            </li>
          ))}
        </ul>
      ) : (
        <p className={placeholder}>No accounts match these filters.</p>
      )}
      {using && (
        <UseReset
          account={using}
          name={name(using)}
          machine={
            machines.find((m) => using.hosts.includes(m.alias)) ?? machines[0]
          }
          close={(tried) => {
            use(undefined);
            if (tried) update("");
          }}
          used={(text) => {
            use(undefined);
            update(text);
          }}
        />
      )}
    </>
  );
}
export function AccountRow({
  label,
  onSave,
  a,
  now,
  threshold,
  attached,
  refills,
  useReset,
  history: opened = false,
}: {
  attached?: string;
  /** Shows the reset history at once. */
  history?: boolean;
  refills?: Refills;
  useReset?: () => void;
  label?: string;
  onSave?: (value: string) => void;
  a: AccountRowData;
  now: number;
  threshold: number;
}) {
  const displayName = (label ?? savedLabel(a)) || a.name || a.method || "";
  const [draft, setDraft] = useState<string>();
  const [history, showHistory] = useState(opened);
  const [problem, setProblem] = useState("");
  const saved = savedResets(a, now);
  return (
    <section className="grid items-center gap-5 @2xl:grid-cols-[minmax(min(21rem,50%),1fr)_minmax(0,1.6fr)]">
      <div className="min-w-0">
        <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
          <h2 className="flex items-center gap-2 text-md">
            <HarnessLogo name={a.title} className="size-5" />
            {a.title}
            {a.plan && (
              <>
                {" "}
                <span className="font-normal text-muted">
                  {planName(a.plan)}
                </span>
              </>
            )}
          </h2>
          {attached && a.activeHarnesses.includes(attached) && (
            <span className={cn(state("in-sync"), "rounded-full")}>Active</span>
          )}
          {a.inactive && (
            <span className={cn(state("unknown"), "rounded-full")}>
              Inactive
            </span>
          )}
          {!attached && !a.inactive && (
            <div
              className={cn(
                state(a.activeHarnesses.length ? "in-sync" : "unknown"),
                "shrink-0 gap-1.5 rounded-full",
              )}
            >
              <span>{a.activeHarnesses.length ? "Active in" : "Saved in"}</span>
              {(a.activeHarnesses.length ? a.activeHarnesses : a.harnesses).map(
                (name) => (
                  <span
                    key={name}
                    role="img"
                    aria-label={name}
                    title={name}
                    className="inline-flex text-ink"
                  >
                    <HarnessLogo name={name} className="size-3.5" />
                  </span>
                ),
              )}
            </div>
          )}
        </div>
        {draft === undefined ? (
          <div className="mt-1 flex min-h-7 items-center gap-2 text-sm">
            <span
              title={displayName}
              className={displayName ? "truncate font-medium" : "text-muted"}
            >
              {displayName || (attached ? "" : "Add label")}
            </span>
            {!attached && (
              <button
                aria-label="Edit account label"
                title="Edit account label"
                className="size-7 rounded-lg p-1 text-muted hover:bg-bg hover:text-purple"
                onClick={() => setDraft(displayName)}
              >
                <Pencil className="size-3.5" />
              </button>
            )}
            {attached && <AccountButtons account={a} attached={attached} />}
          </div>
        ) : (
          <form
            className="mt-2 flex flex-wrap items-center gap-2 text-sm"
            onSubmit={(e) => {
              e.preventDefault();
              const value = draft.trim();
              onSave?.(value === (a.name || a.method) ? "" : value);
              setDraft(undefined);
            }}
          >
            <input
              autoFocus
              aria-label={"Label for " + a.tool}
              placeholder={a.name || a.method || "Account label"}
              className="min-w-0 flex-1 basis-32"
              maxLength={Math.max(50, displayName.length)}
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Escape") setDraft(undefined);
              }}
            />
            <button type="submit" className={primary}>
              Save
            </button>
            <button type="button" onClick={() => setDraft(undefined)}>
              Cancel
            </button>
          </form>
        )}
        {saved && (
          <div className="mt-1 flex flex-wrap items-center gap-x-3 gap-y-1.5 text-sm">
            <span className={expiresSoon(a, now) ? "text-warn" : ""}>
              {saved}
            </span>
            {!attached &&
              (a.tool === "Claude Code" ? (
                <ClaudeUsage failed={setProblem}>Use on claude.ai</ClaudeUsage>
              ) : (
                <button
                  className={cn(outline, "min-h-7 px-2.5 text-xs")}
                  onClick={useReset}
                >
                  Use reset…
                </button>
              ))}
          </div>
        )}
        {problem && <small role="alert">{problem}</small>}
        {!attached && (a.hosts.length > 1 || a.host) && (
          <small>
            On{" "}
            {new Intl.ListFormat("en").format(
              a.hosts.map((host) => host || "this computer"),
            )}
          </small>
        )}
      </div>
      {a.inactive ? (
        <small>
          {!a.savedLogin
            ? "Remembered for " + a.tool
            : "Saved " +
              a.tool +
              " sign-in" +
              (a.savedStorage === "file"
                ? ", in a private file"
                : a.savedStorage === "keyring"
                  ? ", in your keyring"
                  : "")}
        </small>
      ) : a.limits?.length ? (
        <div className="grid grid-cols-[repeat(auto-fit,minmax(min(210px,100%),1fr))] gap-5 [&>div]:mt-0">
          <Limits a={a} now={now} threshold={threshold} />
        </div>
      ) : (
        <small className="max-w-[44ch]">
          {a.limitsNote ?? "Quota unavailable"}
        </small>
      )}
      {refills && !!a.limits?.length && (
        <div className="-mt-2 @2xl:col-span-2">
          <button
            className="-ml-2 min-h-7 gap-1 px-2 text-sm text-muted hover:text-ink"
            aria-expanded={history}
            onClick={() => showHistory(!history)}
          >
            <ChevronRight
              className={cn(
                "size-3.5 motion-full:transition-transform",
                history && "rotate-90",
              )}
            />
            Reset history
          </button>
          {history && <RefillHistory a={a} refills={refills} now={now} />}
        </div>
      )}
    </section>
  );
}
