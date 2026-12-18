import { ArrowUpCircle, RefreshCw } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { Dialog } from "../components/Dialog";
import { alert, cn, line, outline, primary } from "../components/ui";
import { call, type Machine } from "../lib/hosts";
import { scope } from "./useReport";

type Version = {
  tool: string;
  version: string;
  latest?: string;
  available?: boolean;
  readOnly?: boolean;
  command?: string;
};
export function useVersions(
  machine: Machine,
  harnesses: string[],
  visible: boolean,
  refresh: number,
) {
  const key = JSON.stringify([machine, harnesses, visible, refresh]);
  const sequence = useRef(0);
  const [report, setReport] = useState<{
    key: string;
    items: Version[];
    checked: boolean;
  }>({ key: "", items: [], checked: false });
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  async function load(check: boolean) {
    const id = ++sequence.current;
    setError("");
    setLoading(true);
    try {
      const result = await call<{ versions: Version[] }>(machine, {
        action: "versions",
        harnesses,
        check,
      });
      if (!Array.isArray(result.versions))
        throw Error("Update RigRune on " + scope(machine));
      if (id === sequence.current)
        setReport({ key, items: result.versions, checked: check });
    } catch (e) {
      if (id === sequence.current) setError(String(e));
    } finally {
      if (id === sequence.current) setLoading(false);
    }
  }
  useEffect(() => {
    if (visible) void load(false);
    return () => {
      sequence.current++;
    };
  }, [key]);
  const active = report.key === key;
  return {
    control: (
      <button disabled={loading} className={outline} onClick={() => load(true)}>
        {loading ? <RefreshCw className="animate-spin" /> : <ArrowUpCircle />}
        {loading
          ? active
            ? "Checking updates…"
            : "Reading versions…"
          : "Check for updates"}
      </button>
    ),
    error,
    badge: (tool: string) => {
      const info = active && report.items.find((v) => v.tool === tool);
      return info ? (
        <VersionBadge
          info={info}
          machine={machine}
          checked={report.checked}
          onUpgrade={(version) => {
            setReport((prev) =>
              prev.key !== key
                ? prev
                : {
                    ...prev,
                    items: prev.items.map((v) =>
                      v.tool === tool ? { tool, version, latest: v.latest } : v,
                    ),
                  },
            );
          }}
        />
      ) : null;
    },
  };
}

function VersionBadge({
  info,
  machine,
  checked,
  onUpgrade,
}: {
  info: Version;
  machine: Machine;
  checked: boolean;
  onUpgrade: (version: string) => void;
}) {
  const { tool, version, available, latest, command } = info;
  const [open, show] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  async function upgrade() {
    setBusy(true);
    setError("");
    try {
      const result = await call<{ version: string }>(machine, {
        action: "upgrade",
        tool,
        installed: version,
        latest,
      });
      onUpgrade(result.version);
      show(false);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }
  return (
    <>
      <small className="font-mono text-muted">v{version}</small>
      {available && command && !info.readOnly ? (
        <button
          className="h-7 rounded-lg bg-bg px-2 text-xs text-purple"
          onClick={() => {
            setError("");
            show(true);
          }}
        >
          <ArrowUpCircle />
          Upgrade to {latest}
        </button>
      ) : available ? (
        <small>
          v{latest} available
          {!info.readOnly && ". Update it with your installer."}
        </small>
      ) : checked ? (
        <small className="text-muted">
          {latest
            ? version === latest
              ? "Up to date"
              : "Latest stable v" + latest
            : "Update check unavailable"}
        </small>
      ) : null}
      {open && (
        <Dialog
          title={"Upgrade " + tool + "?"}
          close={() => show(false)}
          busy={busy}
        >
          <div className="grid gap-3 text-sm">
            <p>
              From v{version} to v{latest} on {scope(machine)}
            </p>
            <p>
              Close running {tool} sessions first. RigRune will run{" "}
              <code>{command}</code> on {scope(machine)}. The updater chooses
              the version for your release channel.
            </p>
            {error && (
              <p role="alert" className={alert}>
                {error}
              </p>
            )}
            <div className={cn(line, "justify-end")}>
              <button disabled={busy} onClick={() => show(false)}>
                Cancel
              </button>
              <button disabled={busy} className={primary} onClick={upgrade}>
                {busy ? "Upgrading…" : "Upgrade"}
              </button>
            </div>
          </div>
        </Dialog>
      )}
    </>
  );
}
