import { storeDevice } from "../lib/devicePreferences";
import { useHarnesses } from "../settings/preferences";
import { useState } from "react";
import { Monitor, Plus, Server } from "lucide-react";
import { call, type Machine } from "../lib/hosts";
import {
  label,
  hostKey,
  readStation,
  cached,
  rememberInventory,
  forgetInventory,
  type Station,
} from "./stations";
import { cn, danger, members, outline, line, primary } from "../components/ui";
import { card, lead } from "./styles";

// Buttons on a machine card.
const small = "min-h-8 text-[12.5px]";
const button = cn(outline, small);

type Props = {
  onAddMachine: () => void;
  all: Machine[];
  stations: Station[];
  run: (task: () => Promise<void>) => Promise<void>;
  store: (station: Station) => void;
  setReceipt: (text: string) => void;
  reset: () => void;
};
export function MachineStatus({
  onAddMachine,
  all,
  stations,
  run,
  store,
  setReceipt,
  reset,
}: Props) {
  const [offline, setOffline] = useState<Machine>();
  const summary = offline && cached(offline);
  const { enabled, compare } = useHarnesses(stations[0].data.harnesses);
  const active = summary?.active
    .map((target) =>
      typeof target === "string"
        ? { harness: target.split(" · ")[1], text: target }
        : {
            harness: target.harness,
            text:
              target.group +
              " for " +
              target.harness +
              ", " +
              (target.project || "Home"),
          },
    )
    .filter((a) => enabled(a.harness))
    .sort((a, b) => compare(a.harness, b.harness));

  const count = (n: number, one: string) =>
    n + " " + (n === 1 ? one : one + "s");
  return (
    <>
      <div className={cn(line, "mb-3")}>
        <h2>Machines</h2>
        <button
          className={primary}
          aria-haspopup="dialog"
          onClick={onAddMachine}
        >
          <Plus /> Add machine
        </button>
      </div>
      <p className={lead}>
        If a connection drops during a change, check its outcome here before you
        try again. An offline list keeps the names of a machine's resources and
        deployments on this computer, so you can look them up while it's
        unreachable.
      </p>
      {all.map((m) => {
        const station = stations.find((s) => s.machine.alias === m.alias);
        const pending = Object.keys(localStorage).filter((k) =>
          k.startsWith("pending:" + hostKey(m) + ":"),
        );
        return (
          <section
            key={m.alias}
            className={cn(
              card,
              "grid grid-cols-[auto_minmax(0,1fr)_auto] items-center gap-3.5 px-4 py-3.5 max-[1180px]:grid-cols-[auto_minmax(0,1fr)]",
            )}
          >
            <span className="grid size-9.5 place-items-center rounded-[9px] bg-bg text-muted">
              {m.alias ? <Server /> : <Monitor />}
            </span>
            <div>
              <b className="text-base">{label(m)}</b>
              <p className="mt-0.5 mb-0 flex items-center gap-1.75">
                <i
                  className={cn(
                    "size-1.75 flex-none rounded-full bg-line shadow-[0_0_0_1px_color-mix(in_srgb,var(--muted)_40%,transparent)]",
                    station &&
                      "bg-[#2fbf8f] shadow-[0_0_0_3px_color-mix(in_srgb,#2fbf8f_22%,transparent)]",
                  )}
                />
                {station
                  ? [
                      count(
                        station.data.inventory.items.filter((r) =>
                          r.readers.some(enabled),
                        ).length,
                        "resource",
                      ),
                      count(
                        station.data.assignments.filter((a) =>
                          enabled(a.target.harness),
                        ).length,
                        "deployment",
                      ),
                      "scanned " +
                        new Date(station.data.now * 1000).toLocaleString(),
                    ].join(" · ")
                  : "Not connected in this view"}
              </p>
            </div>
            <div className="flex flex-wrap items-center justify-end gap-2 max-[1180px]:col-start-2 max-[1180px]:justify-start">
              <button
                className={button}
                onClick={() =>
                  run(async () => {
                    store(await readStation(m));
                    reset();
                  })
                }
              >
                Rescan
              </button>
              {station && (
                <button
                  className={button}
                  onClick={() =>
                    run(async () => {
                      rememberInventory(station);
                      setOffline(m);
                      setReceipt("Saved an offline list for " + label(m));
                    })
                  }
                >
                  Save offline list
                </button>
              )}
              {cached(m) && (
                <>
                  <button className={button} onClick={() => setOffline(m)}>
                    View offline
                  </button>
                  <button
                    className={cn(danger, small)}
                    onClick={() => {
                      forgetInventory(m);
                      setOffline(undefined);
                      setReceipt("Removed list for " + label(m));
                    }}
                  >
                    Forget list
                  </button>
                </>
              )}
              {pending.map((key) => {
                const id = localStorage.getItem(key)!;
                return (
                  <button
                    key={key}
                    className={button}
                    onClick={() =>
                      run(async () => {
                        const result = await call<{ status: string }>(m, {
                          action: "outcome",
                          id,
                        });
                        setReceipt(
                          label(m) +
                            ": " +
                            result.status +
                            " (change " +
                            id.slice(0, 12) +
                            ")",
                        );
                        if (
                          ["Applied", "Restored", "Unknown"].includes(
                            result.status,
                          )
                        )
                          storeDevice(key, null);
                        store(await readStation(m));
                      })
                    }
                  >
                    Check outcome of change {id.slice(0, 10)}
                  </button>
                );
              })}
            </div>
          </section>
        );
      })}
      {offline && summary && (
        <div className={card}>
          <h3 className="mt-0">{label(offline)} is offline</h3>
          <p className="my-2 text-muted">
            Last read {new Date(summary.time).toLocaleString()}.
          </p>
          {active?.map(({ text: t }, i) => (
            <p key={i} className="my-2">
              {t}
            </p>
          ))}
          <div className={cn(members, "mt-2.5")}>
            {summary.resources
              .filter((_, i) => summary.readers?.[i]?.some(enabled) ?? true)
              .map((t, i) => (
                <p key={i} className="mx-2.75 my-1">
                  {t}
                </p>
              ))}
          </div>
        </div>
      )}
    </>
  );
}
