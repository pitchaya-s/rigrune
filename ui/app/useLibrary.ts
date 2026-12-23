import { storeDevice } from "../lib/devicePreferences";
import { useEffect, useState, useRef, useCallback } from "react";
import type { Snapshot } from "../lib/types";
import {
  call,
  checkSnapshot,
  local,
  knownMachines,
  type Machine,
} from "../lib/hosts";

export function useLibrary() {
  const machine = useRef<Machine>(local);
  const [known, setKnown] = useState(knownMachines);
  const [stale, setStale] = useState(false);
  function remember(next: Machine[]) {
    storeDevice("machines", next);
    setKnown(next);
  }
  const request = useCallback(
    <T>(payload: object) => call<T>(machine.current, payload),
    [],
  );
  const [snapshot, setSnapshot] = useState<Snapshot>();
  const [problem, setProblem] = useState("");
  const [busy, setBusy] = useState(false);
  const running = useRef(false);
  const working = useRef(busy);
  working.current = busy;
  const load = useCallback(
    async (
      payload: object = { action: "scan" },
      after?: (data: Snapshot) => void,
    ) => {
      if (running.current) return;
      running.current = true;
      setBusy(true);
      setProblem("");
      try {
        const data = checkSnapshot(await request<Snapshot>(payload));
        setStale(false);
        setSnapshot(data);
        after?.(data);
      } catch (e) {
        setProblem(String(e));
        setStale(true);
      } finally {
        setBusy(false);
        running.current = false;
      }
    },
    [request],
  );
  useEffect(() => {
    void load();
  }, [load]);
  const latest = useRef(snapshot);
  latest.current = snapshot;
  const refreshed = useRef(0);
  // Rescan without interrupting. Anything else that runs meanwhile wins, and
  // a failure only means the next manual rescan reports it.
  const refresh = useCallback(async () => {
    const before = latest.current;
    const waiting = () =>
      running.current ||
      working.current ||
      latest.current !== before ||
      !!document.querySelector("dialog[open]");
    if (
      !before ||
      machine.current.alias ||
      Date.now() - refreshed.current < 10_000 ||
      waiting()
    )
      return;
    refreshed.current = Date.now();
    try {
      const data = checkSnapshot(await request<Snapshot>({ action: "scan" }));
      const text = (s: Snapshot) => JSON.stringify({ ...s, now: 0 });
      if (!waiting() && text(data) !== text(before)) setSnapshot(data);
    } catch {
      // Keep the last result.
    }
  }, [request]);
  useEffect(() => {
    if (!snapshot || snapshot.history.pending || stale) return;
    const times = snapshot.assignments.flatMap((a) =>
      a.expires ? [a.expires] : [],
    );
    if (!times.length) return;
    const due = Date.now() + 1000 * (Math.min(...times) - snapshot.now);
    let timer: number;
    function expire() {
      if (
        working.current ||
        running.current ||
        document.querySelector("dialog[open]")
      )
        timer = window.setTimeout(expire, 5000);
      else void load({ action: "expire" });
    }
    timer = window.setTimeout(expire, Math.max(1000, due - Date.now()));
    return () => window.clearTimeout(timer);
  }, [snapshot, stale, load]);
  function openMachine(next: Machine, data: Snapshot) {
    setProblem("");
    const current = { alias: next.alias, identity: data.identity };
    if (next.alias)
      remember([...known.filter((m) => m.alias !== next.alias), current]);
    machine.current = current;

    setStale(false);
    setSnapshot(data);
  }
  async function switchMachine(next: Machine) {
    if (running.current) return false;
    running.current = true;
    setBusy(true);
    setProblem("");
    try {
      const data = checkSnapshot(
        await call<Snapshot>(next, { action: "scan" }),
      );
      openMachine(next, data);
      return true;
    } catch (e) {
      setProblem(String(e));
      return false;
    } finally {
      setBusy(false);
      running.current = false;
    }
  }
  return {
    machine: machine.current,
    known,
    remember,
    request,
    snapshot,
    setSnapshot,
    stale,
    problem,
    setProblem,
    busy,
    setBusy,
    load,
    refresh,
    openMachine,
    switchMachine,
  };
}
