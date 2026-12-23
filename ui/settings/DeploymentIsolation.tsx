import { useState } from "react";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import { SwitchButton } from "../components/SwitchButton";
import { alert, cn } from "../components/ui";
import { call, checkSnapshot, type Machine } from "../lib/hosts";
import type { IsolationSwitch, Snapshot } from "../lib/types";
import { useHarnesses } from "./preferences";

function describe(s: IsolationSwitch) {
  if (s.harness === "OpenCode" || s.harness === "Kilo Code")
    return "Blocks skills deployed only to other harnesses by name. Claude instructions in CLAUDE.md can still load.";
  if (s.harness === "Grok" && s.folders.includes(".claude"))
    return "Skips Claude Code and Cursor skills, commands, hooks, instructions, rules and MCP settings from those tools. Grok can still discover Claude subagents and project .mcp.json files.";
  if (s.harness === "GitHub Copilot")
    return "Skips .claude/skills in projects. Copilot CLI can still load project hooks, agents, commands, instructions and settings.";
  if (s.folders.length)
    return "Skips skills in " + s.folders.join(" and ") + ".";
  return "Hides skills RigRune deploys only to other harnesses.";
}

const cursor =
  "In Cursor, turn off Settings → Rules, Skills, Subagents → Include third-party Plugins, Skills, and other configs. RigRune cannot verify this setting or enforce it in the CLI.";

export function DeploymentIsolation({
  machine,
  snapshot,
  busy,
  setBusy,
  changed,
}: {
  machine: Machine;
  snapshot: Snapshot;
  busy: boolean;
  setBusy: (v: boolean) => void;
  changed: (snapshot: Snapshot) => void;
}) {
  const [working, setWorking] = useState<{ harness: string; on: boolean }>();
  const [error, setError] = useState("");
  const switches = snapshot.compat ?? [];
  const names = useHarnesses(snapshot.harnesses).visible.map((h) => h.name);
  async function flip(harness: string, on: boolean) {
    setBusy(true);
    setWorking({ harness, on });
    setError("");
    try {
      const payload = { action: "compat", harness, on, now: true };
      changed(checkSnapshot(await call<Snapshot>(machine, payload)));
    } catch (e) {
      setError(String(e));
    } finally {
      setWorking(undefined);
      setBusy(false);
    }
  }
  const rows = names.filter(
    (n) => n === "Cursor" || switches.some((s) => s.harness === n),
  );
  if (!switches.length)
    return (
      <p>Update RigRune on this machine to manage deployment isolation.</p>
    );
  return (
    <>
      {error && (
        <p role="alert" className={cn(alert, "mb-3")}>
          {error}
        </p>
      )}
      <ul className="m-0 list-none divide-y divide-line rounded-xl border border-line p-0">
        {rows.map((name) => {
          const s = switches.find((s) => s.harness === name);
          return (
            <li key={name} className="px-4 py-3">
              <div className="flex items-start gap-3">
                <HarnessLogo name={name} className="mt-0.5 size-5" />
                <div className="min-w-0 flex-1">
                  <b className="block">{name}</b>
                  <p className="m-0 text-sm text-muted">
                    {s ? describe(s) : cursor}
                  </p>
                  {s?.on && s.applied === false && s.waiting && (
                    <p className="m-0 mt-1 text-sm">
                      Isolation is incomplete. Review the next deployment.
                    </p>
                  )}
                  {!!s?.denied?.length && (
                    <p className="m-0 mt-1 text-sm">
                      Hiding {s.denied.join(", ")}
                    </p>
                  )}
                </div>
                {s && (
                  <SwitchButton
                    title={name + " · Deployment isolation"}
                    on={working?.harness === name ? working.on : s.on}
                    disabled={busy}
                    set={(on) => flip(name, on)}
                  />
                )}
              </div>
            </li>
          );
        })}
      </ul>
      <p className="mt-3 mb-0 text-sm text-muted">
        Restart a harness after changing its switch. History can undo the
        change.
      </p>
    </>
  );
}
