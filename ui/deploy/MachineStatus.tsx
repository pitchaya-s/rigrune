import { storeDevice, useDeviceKeys } from "../lib/devicePreferences";
import { useHarnesses } from "../settings/preferences";
import { useState } from "react";
import { Download, List, Monitor, Server, Trash2 } from "lucide-react";
import { MenuButton, type MenuItem } from "../components/ContextMenu";
import { useNow } from "../lib/now";
import { when } from "../lib/when";
import { call, inSentence, type Machine } from "../lib/hosts";
import {
  label,
  hostKey,
  readStation,
  rememberInventory,
  forgetInventory,
  useInventories,
  useInventory,
  type Station,
} from "./stations";
import { cn, members, outline } from "../components/ui";
import { card, lead } from "./styles";

// Buttons beside a machine.
const button = cn(outline, "min-h-8 text-xs");

type Props = {
  all: Machine[];
  stations: Station[];
  run: (task: () => Promise<void>) => Promise<void>;
  store: (station: Station) => void;
  setReceipt: (text: string) => void;
  reset: () => void;
};
export function MachineStatus({
  all,
  stations,
  run,
  store,
  setReceipt,
  reset,
}: Props) {
  const [offline, setOffline] = useState<Machine>();
  const summary = useInventory(offline);
  const listed = useInventories();
  const unfinished = useDeviceKeys("pending:");
  const now = useNow();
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
      <p className={lead}>
        If a connection drops during a change, check its outcome here before you
        try again. An offline list keeps the names of a machine's resources and
        deployments on this computer, so you can look them up while it's
        unreachable.
      </p>
      {all.map((m) => {
        const station = stations.find((s) => s.machine.alias === m.alias);
        const pending = unfinished.filter((k) =>
          k.startsWith("pending:" + hostKey(m) + ":"),
        );
        const lists: MenuItem[] = [
          ...(station
            ? [
                {
                  label: "Save offline list",
                  icon: <Download />,
                  onSelect: () =>
                    void run(async () => {
                      rememberInventory(station);
                      setOffline(m);
                      setReceipt(
                        "Saved an offline list for " + inSentence(m.alias),
                      );
                    }),
                },
              ]
            : []),
          ...(listed(m)
            ? [
                {
                  label: "View offline list",
                  icon: <List />,
                  onSelect: () => setOffline(m),
                },
                {
                  label: "Forget offline list",
                  icon: <Trash2 />,
                  danger: true,
                  onSelect: () => {
                    forgetInventory(m);
                    setOffline(undefined);
                    setReceipt("Removed list for " + inSentence(m.alias));
                  },
                },
              ]
            : []),
        ];
        const Icon = m.alias ? Server : Monitor;
        return (
          <section
            key={m.alias}
            aria-label={label(m)}
            className="flex flex-wrap items-center gap-x-3 gap-y-2 border-t border-hairline py-3.5"
          >
            <Icon className="self-start text-muted" />
            <div className="min-w-60 flex-1">
              <h2 className="text-sm">{label(m)}</h2>
              <p className="m-0">
                {station
                  ? count(
                      station.data.inventory.items.filter((r) =>
                        r.readers.some(enabled),
                      ).length,
                      "resource",
                    ) +
                    " and " +
                    count(
                      station.data.assignments.filter((a) =>
                        enabled(a.target.harness),
                      ).length,
                      "deployment",
                    ) +
                    ". Scanned " +
                    when(station.data.now, now) +
                    "."
                  : "Not connected in this view."}
              </p>
            </div>
            <div className="flex flex-wrap items-center gap-2">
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
              <button
                className={button}
                onClick={() =>
                  run(async () => {
                    store(await readStation(m));
                    reset();
                  })
                }
              >
                {station ? "Rescan" : "Connect"}
              </button>
              {lists.length > 0 && (
                <MenuButton
                  label={"More actions for " + label(m)}
                  menu={"Actions for " + label(m)}
                  items={lists}
                  end
                />
              )}
            </div>
          </section>
        );
      })}
      {offline && summary && (
        <div className={card}>
          <h3 className="mt-0">{label(offline)} is offline</h3>
          <p className="my-2 text-muted">
            Last read {when(summary.time / 1000, now)}.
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
