import { storeDevice } from "../lib/devicePreferences";
import { useEffect, useMemo, useState, useRef, useCallback } from "react";
import type { Catalog, Snapshot } from "../lib/types";
import {
  call,
  checkSnapshot,
  local,
  knownMachines,
  type Machine,
} from "../lib/hosts";

/** What went wrong. Another machine can have an older RigRune. */
const problemOf = (error: unknown, { alias }: Machine) =>
  alias && String(error).includes("unknown variant")
    ? `RigRune on ${alias} can’t do this yet. Update it there, then reconnect.`
    : String(error);

/** A change to the catalog. It can run more than once, each time on a copy. */
type Edit = { edit: (catalog: Catalog) => void; after?: () => void };

let last: { from: Catalog; edits: Edit[]; draft: Catalog } | undefined;
/** What shows is also what gets saved. Copying a large catalog takes a while. */
function edited(from: Catalog, edits: Edit[]) {
  if (last?.from === from && last.edits === edits) return last.draft;
  const draft = structuredClone(from);
  for (const { edit } of edits) edit(draft);
  last = { from, edits, draft };
  return draft;
}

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
  const [saved, setSaved] = useState<Snapshot>();
  const latest = useRef(saved);
  const setSnapshot = useCallback((data: Snapshot) => {
    latest.current = data;
    setSaved(data);
  }, []);
  // Changes to the catalog show at once, while RigRune still saves them.
  const [edits, setEdits] = useState<Edit[]>([]);
  const unsaved = useRef(edits);
  const snapshot = useMemo(
    () =>
      saved && edits.length
        ? { ...saved, catalog: edited(saved.catalog, edits) }
        : saved,
    [saved, edits],
  );
  const [problem, setProblem] = useState("");
  const [working, setBusy] = useState(false);
  // A dialog stays open until what it changed is saved.
  const busy = working || edits.some((e) => e.after);
  const running = useRef(false);
  const isBusy = useRef(busy);
  isBusy.current = busy;
  const turn = useRef(Promise.resolve());
  const load = useCallback(
    async (
      payload: object = { action: "scan" },
      after?: (data: Snapshot) => void,
    ) => {
      if (running.current) return;
      running.current = true;
      setBusy(true);
      setProblem("");
      const shown = latest.current?.version;
      const answer = async () => {
        // Saving what was on screen led to another version.
        if ("version" in payload && payload.version === shown)
          payload = { ...payload, version: latest.current?.version };
        try {
          const data = checkSnapshot(await request<Snapshot>(payload));
          setStale(false);
          setSnapshot(data);
          after?.(data);
        } catch (e) {
          setProblem(problemOf(e, machine.current));
          setStale(true);
        } finally {
          setBusy(false);
          running.current = false;
        }
      };
      await (turn.current = turn.current.then(answer));
    },
    [request, setSnapshot],
  );
  const save = useCallback(async () => {
    while (unsaved.current.length) {
      const edits = unsaved.current;
      const { version, catalog } = latest.current!;
      try {
        const data = checkSnapshot(
          await request<Snapshot>({
            action: "save",
            version,
            catalog: edited(catalog, edits),
          }),
        );
        unsaved.current = unsaved.current.slice(edits.length);
        setSnapshot(data);
        for (const { after } of edits) after?.();
      } catch (e) {
        unsaved.current = [];
        setProblem(String(e));
        setStale(true);
      }
      setEdits(unsaved.current);
    }
  }, [request, setSnapshot]);
  const change = useCallback(
    (edit: Edit["edit"], after?: Edit["after"]) => {
      const waiting = unsaved.current.length > 0;
      unsaved.current = [...unsaved.current, { edit, after }];
      setEdits(unsaved.current);
      setProblem("");
      if (!waiting) turn.current = turn.current.then(save);
    },
    [save],
  );
  useEffect(() => {
    void load();
  }, [load]);
  const refreshed = useRef(0);
  // Rescan without interrupting. Anything else that runs meanwhile wins, and
  // a failure only means the next manual rescan reports it.
  const refresh = useCallback(async () => {
    const before = latest.current;
    const waiting = () =>
      running.current ||
      isBusy.current ||
      unsaved.current.length > 0 ||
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
      const same = (key: keyof Snapshot) =>
        key === "now" ||
        data[key] === before[key] ||
        JSON.stringify(data[key]) === JSON.stringify(before[key]);
      const keys = Object.keys(data) as (keyof Snapshot)[];
      if (!waiting() && !keys.every(same)) setSnapshot(data);
    } catch {
      // Keep the last result.
    }
  }, [request, setSnapshot]);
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
        isBusy.current ||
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
    await turn.current;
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
    change,
    refresh,
    openMachine,
    switchMachine,
  };
}
