import { useEffect, useRef, useState } from "react";
import { Dialog } from "../components/Dialog";
import { alert, cn, line, outline, primary } from "../components/ui";
import { call, checkSnapshot, type Machine } from "../lib/hosts";
import type { Snapshot } from "../lib/types";

type Props = {
  known: Machine[];
  switchLibrary?: boolean;
  connected: (machine: Machine, data: Snapshot) => void;
  close: () => void;
};

export function AddMachineDialog({
  known,
  switchLibrary,
  connected,
  close,
}: Props) {
  const [alias, setAlias] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const input = useRef<HTMLInputElement>(null);
  const name = alias.trim();
  const duplicate = known.some((m) => m.alias === name);
  useEffect(() => {
    if (!busy) input.current?.focus();
  }, [busy]);

  async function submit() {
    if (busy || !name || duplicate) return;
    setBusy(true);
    setError("");
    try {
      const data = checkSnapshot(
        await call<Snapshot>({ alias: name }, { action: "scan" }),
      );
      if (!data.identity) throw Error("Missing remote installation identity.");
      connected({ alias: name, identity: data.identity }, data);
      close();
    } catch (e) {
      setError(String(e));
      setBusy(false);
    }
  }

  return (
    <Dialog title="Add machine" close={close} busy={busy}>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void submit();
        }}
      >
        <label className="mt-4 block font-[550]">
          SSH alias or hostname
          <input
            ref={input}
            className="mt-1.5"
            value={alias}
            required
            disabled={busy}
            placeholder="build-server"
            spellCheck={false}
            autoComplete="off"
            onChange={(e) => {
              setAlias(e.target.value);
              setError("");
            }}
          />
        </label>
        <p className="mt-2 mb-0 text-sm leading-relaxed">
          Use a trusted SSH host with the matching RigRune CLI on its PATH.
        </p>
        {(duplicate || error) && (
          <p
            role="alert"
            className={cn(alert, "mt-3 mb-0 text-sm wrap-anywhere")}
          >
            {duplicate ? "This machine is already listed." : error}
          </p>
        )}
        <div className={cn(line, "mt-5 justify-end")}>
          <button
            type="button"
            className={outline}
            disabled={busy}
            onClick={close}
          >
            Cancel
          </button>
          <button className={primary} disabled={busy || !name || duplicate}>
            {busy
              ? "Connecting…"
              : switchLibrary
                ? "Connect and switch"
                : "Connect"}
          </button>
        </div>
      </form>
    </Dialog>
  );
}
