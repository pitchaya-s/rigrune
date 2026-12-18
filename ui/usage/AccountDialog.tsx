import { Dialog } from "../components/Dialog";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import { alert, cn, line, primary } from "../components/ui";
import type { Task, Controls } from "./AccountActions";
import { providers, type Account } from "./data";
const hints: Record<string, string> = {
  Pi: "Use /login or /logout to manage a provider.",
  Hermes: "Choose an inference provider and configure your account.",
  OpenClaw: "Follow the provider authentication prompts.",
  Goose: "Choose a provider in the configuration menu.",
  Cline: "Choose a provider and complete authentication.",
  "GitHub Copilot": "Use /user in Copilot to switch or remove accounts.",
  "Gemini CLI": "Use /auth in Gemini to choose your sign-in method.",
};
const titles: Record<string, string> = {
  choose: "Add account",
  add: "Add account",
  "park-login": "Add account",
  recover: "Recover account switch",
  options: "Account options",
  switch: "Switch account",
  login: "Sign in",
  logout: "Sign out",
  forget: "Forget account",
  provider: "Change provider account",
  manage: "Manage accounts",
  check: "Check account",
};

export function AccountDialog({
  task,
  tools,
  open,
  busy,
  error,
  run,
}: Omit<Controls, "open"> & {
  task: Task;
  open: (next?: Task) => void;
  busy: boolean;
  error: string;
  run: () => void;
}) {
  const { operation: op, tool, name, service } = task;
  const cli = tools.find((a) => a.tool === tool);
  const native =
    !cli?.browserLogin && cli?.actions?.includes("manage") ? "manage" : "login";
  const provider = ["OpenCode", "Kilo Code"].includes(tool);
  const active = !!cli?.connected && cli.name === name;
  const command =
    tool === "Codex" ? "codex" : tool === "Antigravity" ? "agy" : "claude";
  const activate = op === "switch" && task.savedLogin;
  const saveFirst = op === "park-login";
  const browser =
    !!cli?.browserLogin &&
    !task.terminal &&
    !activate &&
    ["login", "switch", "add", "park-login"].includes(op);
  const machine = cli?.host || "this computer";
  const primaryLabel = activate
    ? "Switch"
    : op === "recover"
      ? "Recover"
      : saveFirst
        ? "Save and sign in"
        : op === "forget"
          ? "Forget"
          : op === "check"
            ? "Refresh accounts"
            : browser
              ? "Continue"
              : "Open terminal";
  function choose(a: Account) {
    open({
      tool: a.tool,
      operation: a.recoveryRequired
        ? "recover"
        : a.canPark
          ? "park-login"
          : ["Codex", "Claude Code", "Antigravity"].includes(a.tool)
            ? "add"
            : ["OpenCode", "Kilo Code"].includes(a.tool)
              ? "provider"
              : !a.browserLogin && a.actions?.includes("manage")
                ? "manage"
                : "login",
    });
  }
  const list =
    "grid max-h-[55vh] gap-1 overflow-auto [&>button]:justify-start [&>button]:rounded-lg [&>button]:px-3 [&>button]:py-2 [&>button:hover]:bg-bg";
  const prompt =
    op === "choose" || op === "options" || (op === "provider" && !service);

  return (
    <Dialog
      title={titles[op] + (tool ? " · " + tool : "")}
      busy={busy}
      close={() => open()}
    >
      {cli?.host && (
        <p className="mb-2 text-sm text-muted">Machine · {cli.host}</p>
      )}
      {name && <p className="mb-3 break-all font-medium">{name}</p>}
      {op === "choose" ? (
        <div className={list}>
          {tools.map((a) => (
            <button key={a.tool} onClick={() => choose(a)}>
              <HarnessLogo name={a.tool} className="size-4" />
              {a.tool}
            </button>
          ))}
        </div>
      ) : op === "options" ? (
        <div className={list}>
          {!active && (
            <button onClick={() => open({ ...task, operation: "switch" })}>
              Switch to this account
            </button>
          )}
          {active && (
            <button onClick={() => open({ ...task, operation: native })}>
              {native === "manage" ? "Manage accounts" : "Refresh sign-in"}
            </button>
          )}
          {active && cli?.actions?.includes("logout") && (
            <button onClick={() => open({ ...task, operation: "logout" })}>
              Sign out
            </button>
          )}
          {!active && !task.savedLogin && (
            <button onClick={() => open({ ...task, operation: "forget" })}>
              Forget account
            </button>
          )}
        </div>
      ) : op === "provider" && !service ? (
        <div className={list}>
          {Object.entries(providers)
            .filter(([, id]) => tool === "Kilo Code" || id !== "kilo")
            .map(([label, id]) => (
              <button key={id} onClick={() => open({ ...task, service: id })}>
                <HarnessLogo name={label} className="size-4" />
                {label}
              </button>
            ))}
          <button onClick={() => open({ ...task, operation: "login" })}>
            Other provider…
          </button>
        </div>
      ) : (
        <div className="grid gap-3 text-sm">
          {op === "recover" ? (
            <p>
              Close {tool} first. RigRune will restore the sign-in from before
              the interrupted switch.
            </p>
          ) : activate || saveFirst ? (
            <>
              <p>
                {saveFirst
                  ? "Save the sign-in for " +
                    cli?.name +
                    " on " +
                    machine +
                    ", then sign in to another account."
                  : "Use this saved sign-in for new " +
                    command +
                    " sessions on " +
                    machine +
                    "."}
              </p>
              <p>
                {tool === "Antigravity"
                  ? "Sign-ins stay in your Linux keyring."
                  : "Inactive sign-ins are stored in private, unencrypted files on " +
                    machine +
                    "."}{" "}
                Close running {tool} sessions first.{" "}
                {saveFirst
                  ? browser
                    ? "If you cancel before signing in, RigRune will try to restore the current account."
                    : "If you cancel sign-in, switch back under Show harness details."
                  : "RigRune will save the outgoing sign-in and verify the selected account."}
              </p>
              {saveFirst && (
                <button
                  disabled={busy}
                  className="justify-self-start text-purple"
                  onClick={() => open({ ...task, operation: "add" })}
                >
                  Use native sign-in without saving
                </button>
              )}
            </>
          ) : browser ? (
            <p>
              Approve sign-in in your browser.{" "}
              {name && op === "switch" ? "Choose " + name + ". " : ""}This can
              replace the active {tool} account on {machine}.
            </p>
          ) : op === "add" ||
            (op === "switch" &&
              ["Codex", "Claude Code", "Antigravity"].includes(tool)) ? (
            <>
              <p>
                Complete {tool} sign-in in the terminal and browser.{" "}
                {name ? "Choose " + name + "." : ""} This can replace the
                current sign-in.
              </p>
              <p>
                New <code>{command}</code> sessions and apps sharing that
                sign-in will use the account. Restart open sessions if needed.
              </p>
            </>
          ) : op === "forget" ? (
            <p>
              Remove this remembered account from RigRune? This does not sign
              you out.
            </p>
          ) : op === "check" ? (
            <p>
              {["Codex", "Claude Code", "Antigravity"].includes(tool)
                ? "Finish signing in. RigRune will check the account automatically for up to two minutes."
                : "Finish in the terminal, then refresh to see the account reported by " +
                  tool +
                  "."}
            </p>
          ) : op === "logout" ? (
            <p>
              Sign out in the terminal? Other sessions using this sign-in may
              lose access.
            </p>
          ) : (
            <p>
              {hints[tool] ??
                "Open " +
                  tool +
                  " in the terminal. Signing in may replace the current " +
                  (provider && service ? service + " " : "") +
                  "account."}{" "}
              {op === "switch" ? "Choose " + name + " in the harness." : ""}
            </p>
          )}
        </div>
      )}
      {error && (
        <p role="alert" className={alert}>
          {error}
        </p>
      )}
      {!prompt && (
        <div className={cn(line, "mt-5 justify-end")}>
          {browser && !cli?.host && (
            <button
              disabled={busy}
              className="mr-auto text-muted"
              onClick={() =>
                open({
                  ...task,
                  terminal: true,
                  operation: tool === "GitHub Copilot" ? "manage" : op,
                })
              }
            >
              Use terminal
            </button>
          )}
          <button disabled={busy} onClick={() => open()}>
            {op === "check" ? "Later" : "Cancel"}
          </button>
          <button className={primary} disabled={busy} onClick={run}>
            {busy ? "Working…" : primaryLabel}
          </button>
        </div>
      )}
    </Dialog>
  );
}
