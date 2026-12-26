import { useEffect, useRef, useState } from "react";
import { Dialog, DialogActions } from "../components/Dialog";
import {
  alert,
  cn,
  line,
  outline,
  primary,
  seg,
  segButton,
} from "../components/ui";
import { call, checkSnapshot, local, type Machine } from "../lib/hosts";
import type { Snapshot } from "../lib/types";

type Props = {
  known: Machine[];
  switchLibrary?: boolean;
  connected: (machine: Machine, data: Snapshot) => void;
  close: () => void;
};

/** What checking an address found, before anything is trusted. */
type Check = {
  alias: string;
  address: string;
  fingerprint: string | null;
  keyType: string | null;
  installed: boolean;
  version: string | null;
  /** The machine is ahead of this computer, so it needs no update. */
  newer: boolean;
  current: string;
  install: string;
};

const modes = ["Address", "Pairing code"] as const;
// Code inside a sentence. Code elements are blocks by default.
const snippet = "inline rounded bg-bg px-1 py-px";
type Mode = (typeof modes)[number];

const setup = <T,>(payload: object) =>
  call<T>(local, { action: "machine", ...payload });

export function AddMachineDialog({
  known,
  switchLibrary,
  connected,
  close,
}: Props) {
  const [mode, setMode] = useState<Mode>("Address");
  const [address, setAddress] = useState("");
  const [code, setCode] = useState("");
  const [name, setName] = useState("");
  const [check, setCheck] = useState<Check>();
  const [busy, setBusy] = useState("");
  const [error, setError] = useState("");
  const first = useRef<HTMLInputElement & HTMLTextAreaElement>(null);
  const alias = name.trim();
  // Without a name, a machine added by address is named after its host.
  const wanted = alias || (mode === "Address" ? hostOf(address) : "");
  const duplicate = !!wanted && known.some((m) => m.alias === wanted);
  useEffect(() => {
    if (!busy && !check) first.current?.focus();
  }, [busy, check, mode]);

  async function run(label: string, task: () => Promise<void>) {
    if (busy) return;
    setBusy(label);
    setError("");
    try {
      await task();
    } catch (e) {
      setError(String(e));
    }
    setBusy("");
  }

  async function open(machine: Machine) {
    const data = checkSnapshot(
      await call<Snapshot>(machine, { action: "scan" }),
    );
    connected(machine, data);
    close();
  }

  // Connect once the person has seen anything that needs a decision.
  async function add(found: Check, update: boolean) {
    const fingerprint = found.fingerprint;
    if (update)
      await setup({ operation: "install", alias: found.alias, fingerprint });
    setBusy("Connecting");
    await open(
      await setup<Machine>({
        operation: "connect",
        alias: found.alias,
        fingerprint,
      }),
    );
  }
  const finish = (found: Check, update: boolean) =>
    run(update ? "Installing" : "Connecting", () => add(found, update));

  function submit() {
    if (duplicate) return;
    if (mode === "Pairing code") {
      if (!code.trim()) return;
      void run("Connecting", async () =>
        open(
          await setup<Machine>({
            operation: "pair",
            code,
            name: alias || null,
          }),
        ),
      );
      return;
    }
    if (!address.trim()) return;
    void run("Checking", async () => {
      const found = await setup<Check>({
        operation: "probe",
        address,
        name: alias || null,
      });
      if (found.fingerprint || found.version !== found.current) {
        setCheck(found);
        return;
      }
      setBusy("Connecting");
      await add(found, false);
    });
  }

  function cancel() {
    // A checked address leaves settings behind until it's connected.
    if (check)
      void setup({ operation: "forget", alias: check.alias }).catch(() => {});
    close();
  }

  const connectLabel = switchLibrary ? "Connect and switch" : "Connect";
  const working =
    busy === "Installing"
      ? "Installing… this can take several minutes"
      : busy && busy + "…";

  return (
    <Dialog title="Add machine" close={cancel} busy={!!busy}>
      {check ? (
        <Review
          check={check}
          busy={!!busy}
          working={working}
          error={error}
          connectLabel={connectLabel}
          back={() => {
            void setup({ operation: "forget", alias: check.alias }).catch(
              () => {},
            );
            setCheck(undefined);
            setError("");
          }}
          finish={(update) => void finish(check, update)}
        />
      ) : (
        <form
          onSubmit={(e) => {
            e.preventDefault();
            submit();
          }}
        >
          <div
            className={cn(seg, "mt-2 w-max")}
            role="group"
            aria-label="How to connect"
          >
            {modes.map((m) => (
              <button
                key={m}
                type="button"
                className={segButton}
                aria-pressed={mode === m}
                disabled={!!busy}
                onClick={() => {
                  setMode(m);
                  setError("");
                }}
              >
                {m}
              </button>
            ))}
          </div>
          {mode === "Address" ? (
            <>
              <label className="mt-4 block font-medium">
                Address
                <input
                  ref={first}
                  className="mt-1.5"
                  value={address}
                  required
                  disabled={!!busy}
                  placeholder="dev@build-server"
                  spellCheck={false}
                  autoComplete="off"
                  onChange={(e) => {
                    setAddress(e.target.value);
                    setError("");
                  }}
                />
              </label>
              <p className="mt-2 mb-0 text-sm leading-relaxed text-muted">
                Signs in with your SSH keys. Add{" "}
                <code className={snippet}>:port</code> if SSH isn’t on port 22.
                A name from your SSH config works too.
              </p>
            </>
          ) : (
            <>
              <p className="mt-4 mb-0 text-sm leading-relaxed">
                On the other machine, run{" "}
                <code className={snippet}>rigrune pair</code> and paste the code
                it shows. A code works once, within 10 minutes.
              </p>
              <label className="mt-3 block font-medium">
                Pairing code
                <textarea
                  ref={first}
                  className="mt-1.5 h-28 min-h-0 font-mono text-sm break-all"
                  value={code}
                  required
                  disabled={!!busy}
                  placeholder="RR1-…"
                  spellCheck={false}
                  autoComplete="off"
                  onChange={(e) => {
                    setCode(e.target.value);
                    setError("");
                  }}
                />
              </label>
            </>
          )}
          <label className="mt-3 block font-medium">
            Name <span className="font-normal text-muted">(optional)</span>
            <input
              className="mt-1.5"
              value={name}
              disabled={!!busy}
              placeholder={
                mode === "Address"
                  ? "The host name"
                  : "The other machine’s name"
              }
              spellCheck={false}
              autoComplete="off"
              onChange={(e) => {
                setName(e.target.value);
                setError("");
              }}
            />
          </label>
          {(duplicate || error) && (
            <p
              role="alert"
              className={cn(alert, "mt-3 mb-0 text-sm wrap-anywhere")}
            >
              {duplicate ? "This machine is already listed." : error}
            </p>
          )}
          <DialogActions cancel={cancel} busy={!!busy}>
            <button
              className={primary}
              disabled={
                !!busy ||
                duplicate ||
                !(mode === "Address" ? address : code).trim()
              }
            >
              {working || connectLabel}
            </button>
          </DialogActions>
        </form>
      )}
    </Dialog>
  );
}

/** The host in `user@host:port`, `[v6]:port` and similar addresses. */
function hostOf(address: string) {
  const host = address.trim().split("@").pop() ?? "";
  if (host.startsWith("[")) return host.slice(1, host.indexOf("]"));
  return host.split(":").length === 2 ? host.split(":")[0] : host;
}

function Review({
  check,
  busy,
  working,
  error,
  connectLabel,
  back,
  finish,
}: {
  check: Check;
  busy: boolean;
  working: string;
  error: string;
  connectLabel: string;
  back: () => void;
  finish: (update: boolean) => void;
}) {
  const differs = check.version !== check.current;
  const update = differs && !check.newer;
  return (
    <div>
      <p className="mt-2 mb-0 font-medium">{check.address}</p>
      {check.fingerprint && (
        <section className="mt-4">
          <h3 className="mt-0 mb-1.5 text-sm font-semibold">New host key</h3>
          <p className="my-0 text-sm leading-relaxed">
            This is the first connection to this machine. Check that its{" "}
            {check.keyType} key matches before you trust it.
          </p>
          <code className="mt-2 block rounded-lg bg-bg p-2.5 text-sm break-all">
            {check.fingerprint}
          </code>
          <p className="mt-2 mb-0 text-sm leading-relaxed text-muted">
            On that machine,{" "}
            <code className={snippet}>
              ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub
            </code>{" "}
            shows it.
          </p>
        </section>
      )}
      {differs && (
        <section className="mt-4">
          <h3 className="mt-0 mb-1.5 text-sm font-semibold">
            {check.installed
              ? "Different RigRune version"
              : "RigRune isn’t installed"}
          </h3>
          <p className="my-0 text-sm leading-relaxed">
            {check.installed
              ? `It runs RigRune ${check.version}. This computer runs ${check.current}. `
              : ""}
            {update
              ? `RigRune can ${check.installed ? "update" : "install"} it there with Cargo:`
              : "If they can’t work together, update RigRune on this computer."}
          </p>
          {update && (
            <code className="mt-2 block rounded-lg bg-bg p-2.5 text-sm wrap-anywhere">
              {check.install}
            </code>
          )}
        </section>
      )}
      {error && (
        <p
          role="alert"
          className={cn(alert, "mt-3 mb-0 text-sm wrap-anywhere")}
        >
          {error}
        </p>
      )}
      <div className={cn(line, "mt-5")}>
        <button
          className={cn(outline, "shrink-0")}
          disabled={busy}
          onClick={back}
        >
          Back
        </button>
        <div className={cn(line, "justify-end")}>
          {update && check.installed && (
            <button
              className={outline}
              disabled={busy}
              onClick={() => finish(false)}
            >
              Skip update
            </button>
          )}
          <button
            className={primary}
            disabled={busy}
            onClick={() => finish(update)}
          >
            {working ||
              (!check.installed
                ? "Install and connect"
                : update
                  ? "Update and connect"
                  : check.fingerprint
                    ? "Trust and connect"
                    : connectLabel)}
          </button>
        </div>
      </div>
    </div>
  );
}
