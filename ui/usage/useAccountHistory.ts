import { useEffect } from "react";
import { useStored } from "../lib/stored";
import { accountRows, type Account } from "./data";

type Identity = { tool: string; name: string };
function valid(value: unknown): value is Identity[] {
  return (
    Array.isArray(value) &&
    value.every(
      (i) => i && typeof i.tool === "string" && typeof i.name === "string",
    )
  );
}
function same(a: Identity, b: Identity) {
  return (
    a.tool === b.tool &&
    a.name.trim().toLowerCase() === b.name.trim().toLowerCase()
  );
}
export function useAccountHistory(items: Account[], alias: string | undefined) {
  const [history, save] = useStored<Identity[]>(
    "accounts:local-identities",
    [],
    valid,
  );
  const local =
    alias !== undefined
      ? items
          .filter(
            (a) =>
              a.host === alias &&
              (!alias || a.browserLogin) &&
              a.installed !== false &&
              (a.actions === undefined || a.actions.length > 0),
          )
          .map((a) =>
            alias
              ? { ...a, actions: ["login"] }
              : a.actions
                ? a
                : {
                    ...a,
                    actions: ["GitHub Copilot", "Gemini CLI"].includes(a.tool)
                      ? ["manage"]
                      : ["login", "logout"],
                  },
          )
      : [];
  // Native pickers own their sessions. Only remember names they actually reported.
  const current = local.flatMap((a) =>
    a.connected && a.name ? [{ tool: a.tool, name: a.name }] : [],
  );
  useEffect(() => {
    if (alias !== "") return;
    const additions = current.filter((a) => !history.some((b) => same(a, b)));
    if (additions.length) save([...history, ...additions].slice(-100));
  }, [items, alias]);
  const inactive: Account[] = [];
  const saved = local.flatMap((a) =>
    (a.savedAccounts ?? []).map((s) => ({ ...s, tool: a.tool })),
  );
  for (const entry of [
    ...saved,
    ...(alias ? [] : history).filter((h) => !saved.some((a) => same(a, h))),
  ]) {
    const login = saved.find((a) => same(a, entry));
    if (
      local.some((a) => a.tool === entry.tool) &&
      !current.some((a) => same(entry, a))
    )
      inactive.push({
        host: alias ?? "",
        tool: entry.tool,
        name: entry.name,
        inactive: true,
        saved: true,
        plan: login?.plan,
        savedLogin: !!login,
        savedStorage: login?.storage,
      });
  }
  return {
    identities: accountRows(
      items.flatMap((a) => [
        a,
        ...inactive.filter(
          (saved) => saved.tool === a.tool && a.host === alias,
        ),
      ]),
    ),
    local,
    forget: (entry: Identity) => save(history.filter((a) => !same(a, entry))),
  };
}
