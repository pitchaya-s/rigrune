import { useState } from "react";
import { Dialog, DialogActions } from "../components/Dialog";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import { Prose } from "../components/Prose";
import {
  alert,
  chip,
  chips,
  cn,
  member,
  members,
  primary,
  seg,
  segButton,
} from "../components/ui";
import type { Decision, Host, RuleChange } from "./rules";

const examples = ["git push", "git reset --hard", "rm -rf", "npm publish"];
export const decisions: Record<Decision, string> = {
  block: "Block",
  ask: "Ask first",
};

/** Asks for a command, what to do about it, and which harnesses do that. */
export function AddRule({
  hosts,
  review,
  close,
}: {
  /** The harnesses in use that are set up here. */
  hosts: Host[];
  /** Resolves once the review is open. */
  review: (changes: RuleChange[]) => Promise<void>;
  close: () => void;
}) {
  const [command, setCommand] = useState("");
  const [decision, setDecision] = useState<Decision>("block");
  const [off, setOff] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const able = (host: Host) =>
    host.blocks && !host.problem && (decision === "block" || host.asks);
  const chosen = hosts.filter((h) => able(h) && !off.includes(h.harness));

  async function submit() {
    setBusy(true);
    setError("");
    try {
      await review(
        chosen.map(({ harness }) => ({ command, harness, decision })),
      );
      close();
    } catch (e) {
      setError(String(e));
      setBusy(false);
    }
  }
  return (
    <Dialog title="Add rule" close={close} busy={busy}>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void submit();
        }}
      >
        <label className="mt-2 block font-medium">
          Command
          <input
            autoFocus
            className="mt-1.5 font-mono"
            value={command}
            required
            disabled={busy}
            placeholder="git push"
            spellCheck={false}
            autoComplete="off"
            onChange={(e) => {
              setCommand(e.target.value);
              setError("");
            }}
          />
        </label>
        <div className={cn(chips, "mt-2")} role="group" aria-label="Examples">
          {examples.map((example) => (
            <button
              key={example}
              type="button"
              className={cn(chip, "font-mono")}
              disabled={busy}
              onClick={() => {
                setCommand(example);
                setError("");
              }}
            >
              {example}
            </button>
          ))}
        </div>
        <p className="mt-2 mb-4 text-sm leading-relaxed text-muted">
          The first words are enough. The rule covers whatever comes after them.
        </p>
        <div className={cn(seg, "w-max")} role="group" aria-label="Rule">
          {(Object.keys(decisions) as Decision[]).map((name) => (
            <button
              key={name}
              type="button"
              className={segButton}
              aria-pressed={decision === name}
              disabled={busy}
              onClick={() => setDecision(name)}
            >
              {decisions[name]}
            </button>
          ))}
        </div>
        {decision === "ask" && (
          <p className="mt-2 mb-0 text-sm text-muted">
            Some harnesses don't ask if you start them with everything approved.
          </p>
        )}
        <h3 className="mt-4 mb-1.5 text-sm font-medium text-ink">Harnesses</h3>
        <div
          className={cn(
            members,
            "max-h-none rounded-lg border border-line p-1",
          )}
        >
          {hosts.map((host) => (
            <label
              key={host.harness}
              className={cn(
                member,
                "py-1",
                !able(host) && "cursor-default text-muted",
              )}
              title={able(host) ? undefined : (host.note ?? undefined)}
            >
              <input
                type="checkbox"
                disabled={busy || !able(host)}
                checked={able(host) && !off.includes(host.harness)}
                onChange={() =>
                  setOff(
                    off.includes(host.harness)
                      ? off.filter((name) => name !== host.harness)
                      : [...off, host.harness],
                  )
                }
              />
              <HarnessLogo name={host.harness} className="size-4" />
              <span>{host.harness}</span>
              {!able(host) && (
                <small>
                  {host.problem
                    ? "Can't be read"
                    : host.blocks
                      ? "Can only block"
                      : "No such rules"}
                </small>
              )}
            </label>
          ))}
        </div>
        {error && (
          <p
            role="alert"
            className={cn(alert, "mt-3 mb-0 text-sm wrap-anywhere")}
          >
            <Prose>{error}</Prose>
          </p>
        )}
        <DialogActions cancel={close} busy={busy}>
          <button
            className={primary}
            disabled={busy || !command.trim() || !chosen.length}
          >
            {busy ? "Checking…" : "Review"}
          </button>
        </DialogActions>
      </form>
    </Dialog>
  );
}
