import { useEffect, useState } from "react";
import { call, type Machine } from "../lib/hosts";

export const scope = (a: Machine) => a.alias || "This computer";
export function useReport<T extends { tool: string; host: string }>(
  action: string,
  machines: Machine[],
  refresh: number,
  harnesses: string[],
  days?: number,
) {
  const [data, setData] = useState<{
    items: T[];
    errors: string[];
    pending: boolean;
    days?: number;
  }>({ items: [], errors: [], pending: true });
  const key = JSON.stringify({ machines, harnesses });
  useEffect(() => {
    let live = true;
    setData({ days, items: [], errors: [], pending: true });
    const {
      machines: targets,
      harnesses: enabled,
    }: { machines: Machine[]; harnesses: string[] } = JSON.parse(key);
    // A terminal-based quota check can take seconds. Keep linked
    // accounts together and avoid extra SSH connections for remote hosts.
    const jobs = targets.flatMap((machine) => {
      const linked = new Map<string, string[]>();
      for (const tool of enabled) {
        const group = ["OpenCode", "Kilo Code"].includes(tool)
          ? "Codex"
          : tool === "Gemini CLI"
            ? "Antigravity"
            : tool;
        if (!linked.has(group)) linked.set(group, []);
        linked.get(group)!.push(tool);
      }
      const groups =
        action === "accounts" && !machine.alias
          ? [...linked.values()]
          : [enabled];
      return groups
        .filter((tools) => tools.length)
        .map((tools) => ({ machine, tools }));
    });
    let remaining = jobs.length;
    const collected: T[] = [];
    const errors: string[] = [];
    if (!remaining) setData({ days, items: [], errors: [], pending: false });
    for (const { machine, tools } of jobs) {
      void call<{
        accounts?: T[];
        rows?: T[];
        skipped?: number;
        unrecognized?: { tool: string; files: number }[];
      }>(machine, {
        action,
        harnesses: tools,
        ...(days && { days }),
      })
        .then((result) => {
          const rows = result.accounts ?? result.rows;
          if (!rows) throw new Error("Update RigRune on " + scope(machine));
          for (const item of rows) {
            const tool =
              item.tool === "Copilot CLI" ? "GitHub Copilot" : item.tool;
            if (tools.includes(tool))
              collected.push({ ...item, tool, host: machine.alias });
          }
          const unknown = (result.unrecognized ?? []).filter((u) =>
            tools.includes(u.tool),
          );
          for (const { tool, files } of unknown)
            errors.push(
              `${scope(machine)}: RigRune couldn’t read usage from ${files} ${tool} ${files === 1 ? "file" : "files"}. ${tool} may have changed its log format. Update RigRune, or report it on GitHub with your ${tool} version.`,
            );
          if (result.skipped && !unknown.length)
            errors.push(
              `${scope(machine)}: ${result.skipped} usage ${result.skipped === 1 ? "file" : "files"} couldn’t be read.`,
            );
        })
        .catch((e) =>
          errors.push(
            scope(machine) + ": " + String(e).replace(/^(Error: )+/, ""),
          ),
        )
        .finally(() => {
          if (!live) return;
          remaining--;
          const items = [...collected].sort(
            (a, b) =>
              enabled.indexOf(a.tool) - enabled.indexOf(b.tool) ||
              targets.findIndex((m) => m.alias === a.host) -
                targets.findIndex((m) => m.alias === b.host),
          );
          setData({ days, items, errors: [...errors], pending: remaining > 0 });
        });
    }
    return () => {
      live = false;
    };
  }, [action, key, refresh, days]);
  return data.days === days ? data : { items: [], errors: [], pending: true };
}
