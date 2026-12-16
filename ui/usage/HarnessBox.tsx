import { ArrowUpRight, LogOut, RefreshCw } from "lucide-react";
import { useState } from "react";
import { Dialog } from "../components/Dialog";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import { alert, cn, line, outline, primary, state } from "../components/ui";
import { call, local } from "../lib/hosts";
import { AccountRow } from "./Accounts";
import type { Account, AccountRowData } from "./data";

const hints: Record<string, string> = {
  Pi: "Use /login or /logout to manage a provider.",
  Hermes: "Choose an inference provider and configure your account.",
  OpenClaw: "Follow the provider authentication prompts.",
  Goose: "Choose a provider in the configuration menu.",
  Cline: "Choose a provider and complete authentication.",
  "GitHub Copilot": "Use /user in Copilot to switch or remove accounts.",
  "Gemini CLI": "Use /auth in Gemini to choose your sign-in method.",
};
const providerLogos = new Map([
  ["github-copilot", "GitHub Copilot"],
  ["github copilot", "GitHub Copilot"],
  ["copilot", "GitHub Copilot"],
  ["google", "Google"],
  ["openai", "OpenAI"],
  ["openai-codex", "OpenAI"],
  ["anthropic", "Anthropic"],
  ["openrouter", "OpenRouter"],
  ["kilo", "Kilo Code"],
  ["kilo code", "Kilo Code"],
]);

export function HarnessBox({
  a,
  refresh,
  identities,
  now,
  threshold,
}: {
  a: Account;
  refresh: () => void;
  identities: AccountRowData[];
  now: number;
  threshold: number;
}) {
  const linked = identities.filter(
    (item) => item.host === a.host && item.harnesses.includes(a.tool),
  );
  const providers = a.providers?.filter(
    (p) => !linked.some((item) => item.title === p),
  );
  const tool = a.tool;
  const [op, setOp] = useState<{
    action: string;
    title: string;
  }>();
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  const [error, setError] = useState("");
  const interactive =
    a.actions?.includes("manage") ??
    ["GitHub Copilot", "Gemini CLI"].includes(tool);
  const canManage = a.actions
    ? interactive || a.actions.includes("login")
    : true;
  async function run() {
    if (!op) return;
    setBusy(true);
    setError("");
    setMessage("");
    try {
      await call(local, {
        action: "accountaction",
        provider: tool,
        operation: op.action,
      });
      setMessage("Finish in the terminal, then refresh account status.");
    } catch (e) {
      setError(String(e));
    } finally {
      setOp(undefined);
      setBusy(false);
    }
  }
  return (
    <section>
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div className="min-w-0">
          <div className="flex flex-wrap items-center gap-3">
            <h2 className="flex items-center gap-2 text-md">
              <HarnessLogo name={tool} className="size-5" />
              {tool}
            </h2>
            <span className={state(a.connected ? "in-sync" : "unknown")}>
              {a.connected
                ? "Signed in"
                : a.connected === false
                  ? "Signed out"
                  : a.providers?.length
                    ? "Configured"
                    : a.name || a.saved
                      ? "Saved"
                      : a.installed === false
                        ? "Not detected"
                        : "CLI installed"}
            </span>
          </div>

          {!!providers?.length && (
            <div className="mt-3 flex flex-wrap items-center gap-2">
              {providers.map((name) => (
                <span
                  key={name}
                  className={cn(
                    state("paused"),
                    "h-7 max-w-full gap-1.5 rounded-md px-2.5 text-ink",
                  )}
                >
                  <HarnessLogo
                    name={providerLogos.get(name.toLowerCase()) ?? name}
                    className="size-4"
                  />
                  <span className="truncate" title={name}>
                    {name}
                  </span>
                </span>
              ))}
            </div>
          )}
        </div>
        {tool === "Windsurf" && (
          <small>Manage sign-in and usage in Windsurf.</small>
        )}
        {tool === "Cursor" && !canManage && a.name && (
          <small>Manage sign-in in Cursor.</small>
        )}
        {!a.host && canManage && (
          <div className="flex flex-wrap items-center gap-2">
            <button
              className={outline}
              onClick={() =>
                setOp({
                  action: interactive ? "manage" : "login",
                  title: interactive ? "Manage accounts" : "Sign in",
                })
              }
            >
              {interactive
                ? "Manage accounts"
                : a.connected
                  ? "Sign in again"
                  : "Sign in"}
              <ArrowUpRight />
            </button>
            {!interactive &&
              a.connected !== false &&
              (a.actions?.includes("logout") ?? true) && (
                <button
                  className="text-muted"
                  onClick={() => setOp({ action: "logout", title: "Sign out" })}
                >
                  <LogOut /> Sign out
                </button>
              )}
          </div>
        )}
      </div>
      {linked.map((item) => (
        <div
          className="mt-5 border-t border-line pt-5"
          key={JSON.stringify([item.tool, item.name])}
        >
          <AccountRow
            attached={tool}
            a={item}
            now={now}
            threshold={threshold}
          />
        </div>
      ))}
      {message && (
        <div role="status" className="mt-3 text-sm">
          {message}
          <button className="text-purple" onClick={refresh}>
            <RefreshCw />
            Refresh
          </button>
        </div>
      )}
      {error && (
        <p role="alert" className={alert}>
          {error}
        </p>
      )}
      {op && (
        <Dialog
          busy={busy}
          close={() => setOp(undefined)}
          title={op.title + " · " + tool}
        >
          <p>
            {"RigRune will open " +
              tool +
              " in your terminal. " +
              (op.action === "logout"
                ? "This may end the current sign-in for other tools using this account."
                : op.action === "manage"
                  ? hints[tool]
                  : "Signing in can replace the current account on this computer.")}
          </p>
          <div className={cn(line, "justify-end")}>
            <button disabled={busy} onClick={() => setOp(undefined)}>
              Cancel
            </button>
            <button disabled={busy} className={primary} onClick={run}>
              {op.action === "logout" ? "Sign out" : "Open terminal"}
            </button>
          </div>
        </Dialog>
      )}
    </section>
  );
}
