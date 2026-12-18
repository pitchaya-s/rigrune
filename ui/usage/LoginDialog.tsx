import { invoke } from "@tauri-apps/api/core";
import { Copy, ExternalLink } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { Dialog } from "../components/Dialog";
import { alert, cn, line, outline, primary } from "../components/ui";
import { call, type Machine } from "../lib/hosts";

type Step = {
  state: string;
  url?: string;
  deviceCode?: string;
  manual?: boolean;
  error?: string;
};
const origins: Record<string, string[]> = {
  "Claude Code": ["claude.ai", "console.anthropic.com", "platform.claude.com"],
  Antigravity: ["accounts.google.com"],
  Codex: ["auth.openai.com"],
  Kiro: ["view.awsapps.com", "device.sso.us-east-1.amazonaws.com", "kiro.dev"],
  "GitHub Copilot": ["github.com"],
};
function trusted(tool: string, link: string) {
  const url = new URL(link);
  return (
    url.protocol === "https:" &&
    !url.username &&
    !url.password &&
    !url.port &&
    origins[tool]?.includes(url.hostname)
  );
}

export function LoginDialog({
  machine,
  tool,
  session,
  finish,
}: {
  machine: Machine;
  tool: string;
  session: string;
  finish: (done: boolean) => void;
}) {
  const [step, setStep] = useState<Step>({ state: "starting" });
  const [code, setCode] = useState("");
  const [notice, setNotice] = useState("");
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState("");
  const cancelling = useRef(false);
  const pending = useRef(false);
  const queued = useRef<(() => void) | undefined>(undefined);
  const live = useRef(true);
  const timer = useRef<number>(0);
  const latest = useRef(finish);
  latest.current = finish;
  function request(operation: string, code?: string) {
    return call<Step>(machine, {
      action: "signin",
      provider: tool,
      operation,
      session,
      code,
    });
  }
  async function update(operation: string) {
    if (pending.current) return;
    pending.current = true;
    window.clearTimeout(timer.current);
    try {
      const next = await request(
        operation,
        operation === "submit" ? code.trim() : undefined,
      );
      if (!live.current) return;
      if (
        next.state === "done" ||
        (next.state === "failed" &&
          cancelling.current &&
          next.error === "Sign-in cancelled")
      ) {
        latest.current(next.state === "done");
        return;
      }
      if (next.state === "failed") throw Error(next.error || "Sign-in failed.");
      if (next.url && !trusted(tool, next.url))
        throw Error("Unexpected sign-in link.");
      if (next.state === "invalid")
        setNotice("Paste only the authorization code.");
      else setStep(next);
      if (operation === "submit") setCode("");
      if (queued.current) {
        const nextAction = queued.current;
        queued.current = undefined;
        queueMicrotask(nextAction);
        return;
      }
      timer.current = window.setTimeout(
        () => void update("poll"),
        cancelling.current ? 150 : machine.alias ? 2300 : 950,
      );
    } catch (e) {
      if (live.current) setFailed(String(e));
    } finally {
      pending.current = false;
      if (live.current && operation === "submit") setBusy(false);
    }
  }
  useEffect(() => {
    live.current = true;
    timer.current = window.setTimeout(() => void update("poll"), 100);
    return () => {
      live.current = false;
      window.clearTimeout(timer.current);
    };
  }, []);
  function act(operation: string) {
    if (busy) return;
    setBusy(true);
    setNotice("");
    cancelling.current = operation === "cancel";
    if (pending.current) queued.current = () => void update(operation);
    else void update(operation);
  }
  function close() {
    if (failed) {
      latest.current(false);
      return;
    }
    act("cancel");
  }
  async function copy(text: string) {
    try {
      await navigator.clipboard.writeText(text);
      setNotice("Copied");
    } catch {
      setNotice("Clipboard unavailable. Select and copy the text manually.");
    }
  }
  const url = step.url;
  const button = cn(
    primary,
    "inline-flex items-center justify-center gap-2 rounded-lg text-sm",
  );
  return (
    <Dialog title={"Sign in to " + tool} close={close} busy={busy && !failed}>
      <div className="grid gap-4 text-sm">
        <p className="text-muted">
          {machine.alias ? "On " + machine.alias : "On this computer"}
        </p>
        {failed ? (
          <p role="alert" className={alert}>
            {failed}
          </p>
        ) : cancelling.current ? (
          <p role="status">Cancelling sign-in…</p>
        ) : url ? (
          <>
            {step.deviceCode ? (
              <>
                <p>
                  Enter or confirm this code on the provider’s page. Keep this
                  window open until approval.
                </p>
                <div className={cn(line, "rounded-xl bg-bg px-4 py-3")}>
                  <code className="select-text text-xl font-semibold tracking-widest">
                    {step.deviceCode}
                  </code>
                  <button
                    aria-label="Copy device code"
                    onClick={() => copy(step.deviceCode!)}
                  >
                    <Copy />
                  </button>
                </div>
              </>
            ) : (
              <p>
                Sign in through {new URL(url).hostname}. If the browser gives
                you a code, paste it here.
              </p>
            )}
            <div className="flex flex-wrap gap-2">
              {location.protocol === "tauri:" ||
              location.hostname === "tauri.localhost" ? (
                <button
                  className={button}
                  onClick={() =>
                    invoke("open_login", { provider: tool, url }).catch(() =>
                      setNotice("Copy the link into your browser."),
                    )
                  }
                >
                  <ExternalLink />
                  Open sign-in page
                </button>
              ) : (
                <a
                  className={button}
                  href={url}
                  target="_blank"
                  rel="noopener noreferrer"
                >
                  <ExternalLink className="size-4" />
                  Open sign-in page
                </a>
              )}
              <button className={outline} onClick={() => copy(url)}>
                <Copy />
                Copy link
              </button>
            </div>
            {step.manual ? (
              <label className="grid gap-2">
                Authorization code
                <input
                  type="password"
                  autoComplete="off"
                  maxLength={4096}
                  value={code}
                  disabled={busy}
                  onChange={(e) => setCode(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" && code.trim()) act("submit");
                  }}
                  placeholder="Paste code"
                />
              </label>
            ) : (
              <small role="status">Waiting for approval…</small>
            )}
          </>
        ) : (
          <p role="status">
            {step.state === "starting"
              ? "Preparing sign-in…"
              : "Checking sign-in…"}
          </p>
        )}
        {notice && <small role="status">{notice}</small>}
        <div className={cn(line, "justify-end")}>
          <button disabled={busy && !failed} onClick={close}>
            {failed ? "Close" : "Cancel"}
          </button>
          {!failed && step.manual && (
            <button
              className={primary}
              disabled={busy || !code.trim()}
              onClick={() => act("submit")}
            >
              Continue
            </button>
          )}
        </div>
      </div>
    </Dialog>
  );
}
