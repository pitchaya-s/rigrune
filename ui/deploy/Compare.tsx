import { storeDevice } from "../lib/devicePreferences";
import { ArrowLeftRight } from "lucide-react";
import { SelectField } from "../components/FilterMenu";
import { useState } from "react";
import { DiffLines, diffBlocks } from "../components/Diff";
import { call, checkSnapshot } from "../lib/hosts";
import { differences, type Digests } from "./comparison";
import { label, hostKey, readStation, type Station } from "./stations";
import type { Snapshot, Resource } from "../lib/types";
import { ScrollTable } from "../components/ScrollTable";
import {
  alert,
  change,
  cn,
  empty,
  outline,
  placeholder,
  primary,
  state as stateChip,
} from "../components/ui";
import {
  buttons,
  dataCell,
  firstHeadCell,
  headCell,
  lead,
  matrix,
  rowHead,
  tableButton,
} from "./styles";

type Entry = { station: Station; digests: Digests; items: Resource[] };
type Pair = { left: Entry; right: Entry; baseline: Record<string, string> };
type Transfer = {
  from: Station;
  to: Station;
  text: string;
  previous?: string;
  prior?: string;
  conflict: boolean;
};
type Props = {
  stations: Station[];
  /** Offered while there is no other machine to compare with. */
  add?: () => void;
  setBusy: (v: boolean) => void;
  changed: (s: Station) => void;
};
// One part of the transfer preview.
const pre = "m-0 text-sm whitespace-pre-wrap";

export function Compare({ stations, add, setBusy, changed }: Props) {
  const [peer, setPeer] = useState(1);
  const [pair, setPair] = useState<Pair>();
  const [draft, setDraft] = useState<Transfer>();
  const [group, setGroup] = useState("Shared");
  const [replace, setReplace] = useState(false);
  const [message, setMessage] = useState("");
  const [filter, setFilter] = useState("");
  async function run(work: () => Promise<void>) {
    setBusy(true);
    setMessage("");
    try {
      await work();
    } catch (e) {
      setMessage(String(e));
    } finally {
      setBusy(false);
    }
  }
  async function compare() {
    setPair(undefined);
    setDraft(undefined);
    const [left, right] = await Promise.all(
      [stations[0], stations[peer]].map(async (s) => {
        const station = await readStation(s.machine);
        changed(station);
        const { digests } = await call<{ digests: Digests }>(s.machine, {
          action: "digests",
          version: station.data.version,
        });
        return { station, digests, items: station.data.inventory.items };
      }),
    );
    const key =
      "baseline:" +
      [hostKey(left.station.machine), hostKey(right.station.machine)]
        .sort()
        .join("|");
    const baseline: Record<string, string> = JSON.parse(
      localStorage.getItem(key) ?? "{}",
    );
    for (const row of differences(left, right, baseline))
      if (row.shared) baseline[row.key] = row.shared;
    storeDevice(key, baseline);
    setPair({ left, right, baseline });
  }
  async function pack(station: Station, id: string) {
    const response = await call<{ package: unknown }>(station.machine, {
      action: "export",
      ids: [id],
    });
    return JSON.stringify(response.package, null, 2);
  }
  async function stage(
    from: Station,
    to: Station,
    source: Resource,
    dest?: Resource,
    conflict = false,
  ) {
    const prior =
      dest &&
      to.data.imports.find(
        (i) =>
          dest.path.startsWith(i.path + "/") &&
          to.data.inventory.items.filter((r) => r.path.startsWith(i.path + "/"))
            .length === 1,
      );
    const text = await pack(from, source.id);
    const previous = dest ? await pack(to, dest.id) : undefined;
    setDraft({ from, to, text, previous, prior: prior?.path, conflict });
    setReplace(false);
    setGroup(from.data.catalog.labels[source.id]?.groups[0] ?? "Shared");
  }
  async function transfer() {
    if (!draft) return;
    const next = checkSnapshot(
      await call<Snapshot>(draft.to.machine, {
        action: replace ? "update" : "import",
        version: draft.to.data.version,
        source: replace ? draft.prior : undefined,
        group,
        package: JSON.parse(draft.text),
      }),
    );
    changed({ machine: draft.to.machine, data: next });
    setPair(undefined);
    setDraft(undefined);
    setMessage(
      "Saved an inactive revision on " +
        label(draft.to.machine) +
        ". Compare again to verify both sides.",
    );
  }
  if (add)
    return (
      <div className={empty}>
        <ArrowLeftRight />
        <h2>Nothing to compare with yet</h2>
        <p>
          Add another machine to see which skills and MCP servers differ, and
          copy them either way.
        </p>
        <button className={outline} onClick={add}>
          Add machine
        </button>
      </div>
    );
  if (stations.length < 2)
    return (
      <p className={cn(change, placeholder)}>
        Connect another machine above to compare and copy resources.
      </p>
    );
  const changes = draft?.previous
    ? diffBlocks(draft.previous, draft.text)
    : undefined;
  return (
    <>
      {message && (
        <p role="status" className={change}>
          {message}
        </p>
      )}
      {draft ? (
        <>
          <h2>
            {label(draft.from.machine)} → {label(draft.to.machine)}
          </h2>
          <p>
            Check every file, argument and URL for secrets, because all of it is
            copied. Nothing already deployed changes.
          </p>
          {draft.conflict && (
            <p className={alert}>
              Both sides changed. Add it as a separate copy unless you know
              which one to keep.
            </p>
          )}
          <div className="max-h-[42vh] overflow-auto rounded-lg bg-bg p-3">
            {changes ? (
              <DiffLines blocks={changes} />
            ) : (
              <pre className={pre}>{draft.text}</pre>
            )}
          </div>
          {draft.prior && (
            <label>
              <input
                type="checkbox"
                checked={replace}
                onChange={(e) => setReplace(e.target.checked)}
              />{" "}
              Update the existing import. This stops if it has local edits or
              deployments.
            </label>
          )}
          {!replace && (
            <label>
              Destination collection
              <input value={group} onChange={(e) => setGroup(e.target.value)} />
            </label>
          )}
          <div className={buttons}>
            <button
              className={cn(outline, "shrink-0")}
              onClick={() => setDraft(undefined)}
            >
              Cancel
            </button>
            <button
              className={cn(primary, "shrink-0")}
              disabled={!replace && !group.trim()}
              onClick={() => run(transfer)}
            >
              {replace ? "Update import" : "Save separate copy"}
            </button>
          </div>
        </>
      ) : (
        <>
          <p className={lead}>
            Compare portable skill and MCP contents. Matching content
            establishes a baseline on this desktop. Missing and unreadable items
            never trigger deletion.
          </p>
          <div className="mb-4 flex flex-wrap items-center gap-2.5">
            <b>{label(stations[0].machine)}</b>
            <span className="text-muted" aria-hidden="true">
              ⇄
            </span>
            <SelectField
              label="Compare with"
              className="w-auto min-w-45"
              value={String(peer)}
              onChange={(next) => {
                setPeer(Number(next));
                setPair(undefined);
              }}
              options={stations.slice(1).map((s, i) => ({
                value: String(i + 1),
                label: label(s.machine),
              }))}
            />
            <button className={outline} onClick={() => run(compare)}>
              Compare now
            </button>
          </div>
          {pair && (
            <>
              <p>
                Opening a transfer displays the selected files and server
                arguments on this desktop.
              </p>
              <input
                type="search"
                className="max-w-90"
                aria-label="Filter comparison"
                placeholder="Filter names or status"
                value={filter}
                onChange={(e) => setFilter(e.target.value)}
              />
              <ScrollTable
                table={{ className: matrix }}
                head={
                  <tr>
                    <th className={firstHeadCell}>Resource</th>
                    <th className={headCell}>
                      {label(pair.left.station.machine)}
                    </th>
                    <th className={headCell}>Status</th>
                    <th className={headCell}>
                      {label(pair.right.station.machine)}
                    </th>
                  </tr>
                }
              >
                <tbody>
                  {differences(pair.left, pair.right, pair.baseline)
                    .filter((r) =>
                      (r.key + " " + r.state)
                        .toLowerCase()
                        .includes(filter.toLowerCase()),
                    )
                    .map(({ key, l, r, state }) => {
                      const canCopy = ![
                        "Duplicate name",
                        "In sync",
                        "Unavailable",
                      ].includes(state);
                      const conflict = ["Different", "Conflict"].includes(
                        state,
                      );
                      return (
                        <tr key={key}>
                          <th className={rowHead}>{key}</th>
                          <td
                            className={dataCell}
                            title={l.map((i) => i.path).join("\n")}
                          >
                            {canCopy && l.length ? (
                              <button
                                className={tableButton}
                                onClick={() =>
                                  run(() =>
                                    stage(
                                      pair.left.station,
                                      pair.right.station,
                                      l[0],
                                      r[0],
                                      conflict,
                                    ),
                                  )
                                }
                              >
                                Push →
                              </button>
                            ) : (
                              l.length || "—"
                            )}
                          </td>
                          <td className={dataCell}>
                            <span
                              className={stateChip(
                                state.toLowerCase().replace(/\s+/g, "-"),
                              )}
                            >
                              {state}
                            </span>
                          </td>
                          <td
                            className={dataCell}
                            title={r.map((i) => i.path).join("\n")}
                          >
                            {canCopy && r.length ? (
                              <button
                                className={tableButton}
                                onClick={() =>
                                  run(() =>
                                    stage(
                                      pair.right.station,
                                      pair.left.station,
                                      r[0],
                                      l[0],
                                      conflict,
                                    ),
                                  )
                                }
                              >
                                ← Pull
                              </button>
                            ) : (
                              r.length || "—"
                            )}
                          </td>
                        </tr>
                      );
                    })}
                </tbody>
              </ScrollTable>
            </>
          )}
        </>
      )}
    </>
  );
}
