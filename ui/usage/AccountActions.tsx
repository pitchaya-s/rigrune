import { ArrowLeftRight, Ellipsis, Plus } from "lucide-react";
import {
  createContext,
  useContext,
  useEffect,
  useState,
  type ReactNode,
} from "react";
import { AccountDialog } from "./AccountDialog";
import { cn, outline, primary } from "../components/ui";
import { LoginDialog } from "./LoginDialog";
import { call, type Machine } from "../lib/hosts";
import { providers, type Account } from "./data";
import { usePreferences } from "../settings/preferences";

export type Task = {
  tool: string;
  operation: string;
  previous?: string;
  savedLogin?: boolean;
  name?: string;
  service?: string;
  session?: string;
  terminal?: boolean;
  /** The operation to continue with after turning on account switching. */
  next?: string;
};
export type Controls = {
  tools: Account[];
  open: (task: Task) => void;
  /** Say what happened, and read the accounts again. */
  update: (message: string) => void;
};
const Context = createContext<Controls>({
  tools: [],
  open: () => {},
  update: () => {},
});
export const useAccountActions = () => useContext(Context);
export function AccountButtons({
  account,
  attached,
}: {
  account: Account;
  attached: string;
}) {
  const { tools, open } = useContext(Context);
  const {
    accountSwitching: [switching],
  } = usePreferences();
  const tool = attached;
  const cli = tools.find((a) => a.tool === tool);
  if (!cli || cli.host !== account.host || cli.recoveryRequired) return null;
  if (["OpenCode", "Kilo Code"].includes(tool) && account.tool === "Codex")
    return (
      <button
        className={cn(outline, "h-7 text-xs")}
        onClick={() => open({ tool, operation: "provider", service: "openai" })}
      >
        Change account
      </button>
    );
  if (tool !== account.tool) return null;
  const task = { tool, name: account.name, savedLogin: account.savedLogin };
  return (
    <>
      {account.inactive && (
        <button
          className={cn(outline, "h-7 px-2 text-xs")}
          onClick={() =>
            open(
              account.savedLogin && !switching
                ? { ...task, operation: "enable-switching", next: "switch" }
                : { ...task, operation: "switch" },
            )
          }
        >
          <ArrowLeftRight />
          Switch to
        </button>
      )}
      <button
        className="size-7 rounded-lg p-1 text-muted hover:bg-bg hover:text-purple"
        aria-label={"Account options for " + (account.name || tool)}
        onClick={() => open({ ...task, operation: "options" })}
      >
        <Ellipsis />
      </button>
    </>
  );
}
export function ProviderButton({
  tool,
  name,
  children,
}: {
  tool: string;
  name: string;
  children: ReactNode;
}) {
  const { tools, open } = useContext(Context);
  const service = Object.entries(providers).find(([key, id]) =>
    [key.toLowerCase(), id].includes(name.toLowerCase()),
  )?.[1];
  return service &&
    tools.some((a) => a.tool === tool) &&
    ["OpenCode", "Kilo Code"].includes(tool) ? (
    <button
      title={"Change " + name + " account"}
      className="max-w-full p-0"
      onClick={() => open({ operation: "provider", tool, service })}
    >
      {children}
    </button>
  ) : (
    children
  );
}
export function AddAccount() {
  const { tools, open } = useContext(Context);
  return tools.length ? (
    <button
      className={primary}
      onClick={() => open({ tool: "", operation: "choose" })}
    >
      <Plus />
      Add account
    </button>
  ) : null;
}
function matchesIdentity(account: Account, task: Task) {
  const actual = account.name?.trim().toLowerCase();
  return (
    account.connected &&
    !!actual &&
    (task.name
      ? actual === task.name.trim().toLowerCase()
      : actual !== task.previous?.trim().toLowerCase())
  );
}
function readIdentity(machine: Machine, tool: string) {
  return call<Account>(machine, {
    action: "accountaction",
    provider: tool,
    operation: "identity",
  });
}
export function AccountActions({
  machine,
  tools,
  children,
  refresh,
  forget,
}: {
  machine: Machine;
  tools: Account[];
  children: ReactNode;
  refresh: () => void;
  forget: (entry: { name: string; tool: string }) => void;
}) {
  const [task, setTask] = useState<Task>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [message, setMessage] = useState("");
  const open = (next?: Task) => {
    setError("");
    setTask(next);
    setMessage("");
  };
  const { operation: op = "", tool = "", name, service } = task ?? {};
  const cli = tools.find((a) => a.tool === tool);
  const native =
    !cli?.browserLogin && cli?.actions?.includes("manage") ? "manage" : "login";
  const verifyDefault =
    op === "check" && ["Codex", "Claude Code", "Antigravity"].includes(tool);
  useEffect(() => {
    if (!verifyDefault || !task || busy) return;
    let live = true,
      attempts = 0;
    let timer = window.setTimeout(check, 1800);
    async function check() {
      const account = await readIdentity(machine, tool).catch(() => undefined);
      if (!live) return;
      if (account && matchesIdentity(account, task!)) {
        open();
        setMessage(tool + " is now signed in as " + account.name + ".");
        refresh();
      } else if (++attempts < 30) timer = window.setTimeout(check, 4000);
    }
    return () => {
      live = false;
      window.clearTimeout(timer);
    };
  }, [task, busy]);
  async function run() {
    if (!task) return;
    if (!cli && op !== "check") {
      setError(
        "Waiting for the harness. Try again after the account check completes.",
      );
      return;
    }
    if (op === "forget" && name) {
      forget({ tool, name });
      open();
      return;
    }
    if (op === "check") {
      if (name || verifyDefault) {
        setBusy(true);
        try {
          const found = verifyDefault
            ? await readIdentity(machine, tool)
            : (
                await call<{ accounts: Account[] }>(machine, {
                  action: "accounts",
                  harnesses: [tool],
                })
              ).accounts.find((a) => a.tool === tool && a.connected);
          if (!found || !matchesIdentity(found, task)) {
            setError(
              "The harness hasn’t confirmed this account. Finish switching and try again.",
            );
            refresh();
            return;
          }
        } catch (e) {
          setError(String(e));
          return;
        } finally {
          setBusy(false);
        }
      }
      open();
      refresh();
      return;
    }
    setBusy(true);
    setError("");
    try {
      if (op === "recover" || (op === "switch" && task.savedLogin)) {
        await call(machine, {
          action: "accountaction",
          provider: tool,
          operation: op === "recover" ? "recover" : "activate",
          email: name,
        });
        open();
        setMessage(
          op === "recover"
            ? "Previous sign-in restored."
            : tool + " is now signed in as " + name + ".",
        );
        refresh();
        return;
      }
      const operation =
        op === "switch"
          ? native
          : op === "provider" || op === "add"
            ? "login"
            : op;
      if (
        cli?.browserLogin &&
        !task.terminal &&
        ["login", "park-login"].includes(operation)
      ) {
        const { session } = await call<{ session: string }>(machine, {
          action: "signin",
          provider: tool,
          operation: op === "park-login" ? "park" : "start",
          email:
            op === "park-login"
              ? cli.name
              : tool === "Claude Code" && op === "switch"
                ? name
                : undefined,
        });
        if (!session) throw Error("Update RigRune on the selected machine.");
        open({ ...task, session });
        return;
      }
      await call(machine, {
        action: "accountaction",
        provider: tool,
        operation,
        ...(tool === "Claude Code" && op === "switch" && name
          ? { email: name }
          : {}),
        ...(op === "park-login" ? { email: cli?.name } : {}),
        ...(service
          ? { service }
          : tool === "Kilo Code" && op === "switch"
            ? { service: "kilo" }
            : {}),
      });
      if (
        op === "switch" ||
        op === "add" ||
        op === "provider" ||
        op === "park-login"
      ) {
        open({
          ...task,
          operation: "check",
          previous: op === "add" || op === "park-login" ? cli?.name : undefined,
        });
        if (op === "park-login") refresh();
      } else {
        open();
        setMessage("Finish in the terminal, then refresh accounts.");
      }
    } catch (e) {
      if (op === "park-login" || task.savedLogin || op === "recover") refresh();
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }
  function update(text: string) {
    setMessage(text);
    refresh();
  }
  return (
    <Context.Provider value={{ tools, open, update }}>
      {message && (
        <p className="mb-3 text-sm text-green" role="status">
          {message}
        </p>
      )}
      {children}
      {task?.session ? (
        <LoginDialog
          machine={machine}
          tool={tool}
          session={task.session}
          finish={async (done) => {
            open();
            refresh();
            if (!done) return;
            if (["Codex", "Claude Code", "Antigravity"].includes(tool)) {
              const account = await readIdentity(machine, tool).catch(
                () => undefined,
              );
              if (
                !account?.connected ||
                (op === "switch" &&
                  name &&
                  account.name?.toLowerCase() !== name.toLowerCase())
              ) {
                setError("");
                setMessage(
                  "Sign-in finished. Check the active account for " +
                    tool +
                    ".",
                );
                return;
              }
              setMessage(
                tool +
                  " signed in" +
                  (account.name ? " as " + account.name : "") +
                  ".",
              );
            } else setMessage(tool + " sign-in completed.");
          }}
        />
      ) : (
        task && (
          <AccountDialog
            task={task}
            tools={tools}
            open={open}
            busy={busy}
            error={error}
            run={run}
          />
        )
      )}
    </Context.Provider>
  );
}
