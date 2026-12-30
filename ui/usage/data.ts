import { when } from "../lib/when";
export const providers: Record<string, string> = {
  OpenAI: "openai",
  Anthropic: "anthropic",
  Google: "google",
  "GitHub Copilot": "github-copilot",
  OpenRouter: "openrouter",
  "Kilo Code": "kilo",
};

export type Counters = {
  input: number;
  output: number;
  cached: number;
  /** Input written to the cache, and the part of it kept for an hour. */
  written?: number;
  written_hour?: number;
  reasoning: number;
  cost: number;
};
export type Row = {
  day: string;
  tool: string;
  session: string;
  model: string;
  project: string;
  tokens: Counters;
  host: string;
};
export type Account = {
  tool: string;
  name?: string;
  plan?: string;
  method?: string;
  connected?: boolean;
  installed?: boolean;
  saved?: boolean;
  actions?: string[];
  browserLogin?: boolean;
  inactive?: boolean;
  canPark?: boolean;
  recoveryRequired?: boolean;
  savedLogin?: boolean;
  savedAccounts?: {
    name: string;
    plan?: string;
    storage?: "keyring" | "file";
  }[];
  savedStorage?: "keyring" | "file";
  providers?: string[];
  providerEmails?: Record<string, string[]>;
  sharesCodexAccount?: boolean;
  sharesAntigravityAccount?: boolean;
  /** Why quota is missing, when the harness says. */
  limitsNote?: string;
  limits?: Limit[];
  /** Resets that the provider saved for this account. */
  resets?: { count: number; items?: { expires?: number }[] };
  host: string;
};
export type Limit = {
  percent: number;
  minutes?: number;
  reset?: number;
  label?: string;
  detail?: string;
  resetLabel?: string;
  /** Where it ends up at the pace so far: used up then, or this full. */
  runsOut?: number;
  projected?: number;
};
/** How one period of a limit ended, or what became of a saved reset. */
export type Refill = {
  tool: string;
  /** In small letters, or empty when a log doesn't say. */
  account: string;
  host: string;
  kind: "due" | "early" | "used" | "expired";
  at: number;
  /** How many seconds before it was due. */
  early?: number;
  limits: { label?: string; minutes?: number; unused: number }[];
};
export function duration(minutes: number) {
  if (minutes < 60) return minutes + "m";
  const [large, small, units] =
    minutes >= 1440
      ? [Math.floor(minutes / 1440), Math.floor((minutes % 1440) / 60), "dh"]
      : [Math.floor(minutes / 60), minutes % 60, "hm"];
  return large + units[0] + (small ? " " + small + units[1] : "");
}
/** How many resets are saved, and when the first one is lost. */
export function savedResets(a: Account, now: number) {
  const count = a.resets?.count ?? 0;
  if (!count) return "";
  const expires = a.resets?.items?.[0]?.expires;
  return (
    `${count} saved ${count === 1 ? "reset" : "resets"}` +
    (expires
      ? `${count > 1 ? ", the first" : ","} expires ${when(expires, new Date(now))}`
      : "")
  );
}

/** Whether a saved reset is lost within three days. */
export function expiresSoon(a: Account, now: number) {
  const expires = a.resets?.count ? a.resets.items?.[0]?.expires : undefined;
  return !!expires && expires * 1000 - now < 3 * 86400000;
}
/** What people call a limit. */
export const limitName = (v: { label?: string; minutes?: number }) =>
  v.label ??
  (v.minutes === 10080
    ? "Weekly"
    : v.minutes && v.minutes % 60 === 0 && v.minutes < 1440
      ? v.minutes / 60 + "-hour"
      : v.minutes
        ? duration(v.minutes)
        : "");
type Rates = { input: number; output: number; cached: number };
export type Prices = Record<string, Rates>;
import defaults from "./model-prices.json";
/** Where the built-in rates come from, for display. */
export const defaultPrices = {
  source: defaults.source,
  updated: defaults.updated,
};
const builtIn = defaults.models as Record<
  string,
  Rates & { written?: number; written_hour?: number }
>;
/** The list price for a model as logs name it: exact ID, without a provider
 *  prefix, or without a release-date suffix. Never a fuzzy match. */
export function listPrice(model: string) {
  const id = model.trim().toLowerCase().split("/").at(-1) ?? "";
  return (
    builtIn[id] ?? builtIn[id.replace(/-\d{4}-?\d{2}-?\d{2}$/, "")] ?? undefined
  );
}
export const total = (t: Counters) => t.input + t.output;
export const compact = (n: number) =>
  n.toLocaleString("en", { notation: "compact", maximumFractionDigits: 2 });
export const money = (n: number) =>
  n.toLocaleString("en", { style: "currency", currency: "USD" });
export function group(
  rows: Row[],
  key: (row: Row) => string,
  prices: Prices = {},
) {
  const groups = new Map<
    string,
    Counters & { sessions: Set<string>; priced: number }
  >();
  for (const r of rows) {
    const label = key(r) || "Unknown";
    const t = groups.get(label) ?? {
      input: 0,
      output: 0,
      cached: 0,
      reasoning: 0,
      cost: 0,
      sessions: new Set<string>(),
      priced: 0,
    };
    const u = r.tokens;
    t.sessions.add(JSON.stringify([r.host, r.tool, r.session]));
    t.input += u.input;
    t.output += u.output;
    t.cached += u.cached;
    t.reasoning += u.reasoning;
    const listed = listPrice(r.model);
    const p = prices[r.model] ?? listed;
    if (u.cost > 0) {
      t.cost += u.cost;
      t.priced += total(u);
    } else if (p && (p.input || p.output || p.cached)) {
      // Your own rate gets the same surcharge for cache writes as the list's.
      const extra = (rate?: number) =>
        listed && rate ? rate / listed.input - 1 : 0;
      const hour = u.written_hour ?? 0;
      const written =
        ((u.written ?? 0) - hour) * extra(listed?.written) +
        hour * extra(listed?.written_hour ?? listed?.written);
      t.cost +=
        ((Math.max(0, u.input - u.cached) + written) * p.input +
          u.cached * p.cached +
          u.output * p.output) /
        1e6;
      t.priced +=
        (p.input ? Math.max(0, u.input - u.cached) : 0) +
        (p.cached ? u.cached : 0) +
        (p.output ? u.output : 0);
    }
    groups.set(label, t);
  }
  return [...groups.entries()].sort((a, b) => total(b[1]) - total(a[1]));
}
const windows: Record<string, number> = {
  Today: 1,
  "Last 7 days": 7,
  "Last 30 days": 30,
  "Last 90 days": 90,
  "Last 180 days": 180,
  "Last 365 days": 365,
};
export const ranges = [
  ...Object.keys(windows),
  "Month to date",
  "Year to date",
];

export function rangeLength(range: string, now: number) {
  const today = new Date(now);
  return range === "Month to date"
    ? today.getUTCDate()
    : range === "Year to date"
      ? Math.floor((now - Date.UTC(today.getUTCFullYear(), 0, 1)) / 86400000) +
        1
      : windows[range];
}

export function days(range: string | number, now: number) {
  const count = typeof range === "number" ? range : rangeLength(range, now);
  return Array.from({ length: count }, (_, i) =>
    new Date(now - (count - i - 1) * 86400000).toISOString().slice(0, 10),
  );
}

export function accountRows(items: Account[]) {
  const migrated = new Set(
    items
      .filter(
        (a) =>
          a.tool === "Gemini CLI" &&
          a.sharesAntigravityAccount &&
          items.some(
            (other) =>
              other.host === a.host &&
              other.tool === "Antigravity" &&
              other.connected,
          ),
      )
      .map((a) => a.host),
  );
  function harnessesFor(a: Account) {
    if (a.inactive) return [a.tool];
    if (a.tool === "Antigravity" && migrated.has(a.host))
      return ["Antigravity", "Gemini CLI"];
    if (a.tool !== "Codex" || !a.connected) return [a.tool];
    return [
      "Codex",
      ...items
        .filter(
          (other) =>
            other.host === a.host &&
            ["OpenCode", "Kilo Code"].includes(other.tool) &&
            other.sharesCodexAccount &&
            other.providers?.includes("OpenAI"),
        )
        .map((other) => other.tool),
    ];
  }
  const rows = items
    .filter(
      (a) =>
        !(a.tool === "Gemini CLI" && !a.inactive && migrated.has(a.host)) &&
        a.tool !== "OpenCode" &&
        a.connected !== false &&
        (a.name || a.connected || a.limits?.length || a.inactive),
    )
    .map((a) => ({
      ...a,
      hosts: [a.host],
      activeHarnesses: a.connected
        ? a.tool === "Codex"
          ? harnessesFor(a)
          : [a.tool]
        : [],
      harnesses: harnessesFor(a),
      title:
        a.tool === "Codex"
          ? "OpenAI"
          : a.tool === "Claude Code"
            ? "Anthropic"
            : a.tool === "Gemini CLI" || a.tool === "Antigravity"
              ? "Google"
              : a.tool,
    }));
  const merged = new Map<string, (typeof rows)[number]>();
  for (const row of rows) {
    const name = row.name?.trim().toLowerCase();
    const key = JSON.stringify([
      row.tool,
      name,
      row.plan?.toLowerCase(),
      name ? null : row.host,
      row.inactive ?? false,
    ]);
    const existing = merged.get(key);
    if (!existing) {
      merged.set(key, row);
      continue;
    }
    existing.hosts.push(row.host);
    existing.activeHarnesses = [
      ...new Set([...existing.activeHarnesses, ...row.activeHarnesses]),
    ];
    existing.harnesses = [
      ...new Set([...existing.harnesses, ...row.harnesses]),
    ];
    // Shared quota snapshots are never additive. Keep the higher reading for each window.
    const limits = [...(existing.limits ?? [])];
    row.limits?.forEach((limit, index) => {
      const i = limits.findIndex(
        (v, j) =>
          v.label === limit.label &&
          (v.label ||
            (v.minutes === limit.minutes && (v.minutes || j === index))),
      );
      if (i < 0) limits.push(limit);
      else if (limit.percent > limits[i].percent) limits[i] = limit;
    });
    existing.limits = limits;
    existing.limitsNote ??= row.limitsNote;
    existing.resets ??= row.resets;
  }
  return [...merged.values()];
}
export type AccountRowData = ReturnType<typeof accountRows>[number];
