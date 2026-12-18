import { ProviderButton, useAccountActions } from "./AccountActions";
import { ArrowUpRight, LogOut } from "lucide-react";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import { cn, outline, state } from "../components/ui";
import { AccountRow } from "./Accounts";
import type { Account, AccountRowData } from "./data";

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
  version,
  identities,
  now,
  threshold,
}: {
  version: React.ReactNode;
  a: Account;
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
  const gateway = tool === "Kilo Code" && a.method === "Kilo Gateway";
  const { open, tools } = useAccountActions();
  const allowed = tools.some((t) => t.tool === tool && t.host === a.host);
  const interactive =
    !a.browserLogin &&
    (a.actions?.includes("manage") ??
      ["GitHub Copilot", "Gemini CLI"].includes(tool));
  const canManage = a.actions
    ? a.browserLogin || interactive || a.actions.includes("login")
    : true;
  return (
    <section>
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div className="min-w-0">
          <div className="flex flex-wrap items-center gap-3">
            <h2 className="flex items-center gap-2 text-md">
              <HarnessLogo name={tool} className="size-5" />
              {tool}
            </h2>
            {version}
            <span className={state(a.connected ? "in-sync" : "unknown")}>
              {gateway && "Gateway · "}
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
                <ProviderButton key={name} name={name} tool={tool}>
                  <span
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
                    {!!a.providerEmails?.[name]?.length && (
                      <span
                        className="min-w-0 truncate font-normal text-muted"
                        title={a.providerEmails[name].join(", ")}
                      >
                        · Saved {a.providerEmails[name].join(", ")}
                      </span>
                    )}
                  </span>
                </ProviderButton>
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
        {allowed && a.recoveryRequired && (
          <button
            className={outline}
            onClick={() => open({ tool, operation: "recover" })}
          >
            Recover switch
          </button>
        )}
        {allowed && canManage && !a.recoveryRequired && (
          <div className="flex flex-wrap items-center gap-2">
            <button
              className={outline}
              onClick={() =>
                open({
                  tool,
                  operation: interactive ? "manage" : "login",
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
            {!a.host &&
              !interactive &&
              (a.connected !== false || !!a.providers?.length) &&
              (a.actions?.includes("logout") ?? true) && (
                <button
                  className="text-muted"
                  onClick={() => open({ tool, operation: "logout" })}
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
    </section>
  );
}
