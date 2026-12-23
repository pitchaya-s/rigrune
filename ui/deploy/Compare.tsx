import { ArrowLeftRight, RefreshCw, Search } from "lucide-react";
import { useState } from "react";
import { SelectField } from "../components/FilterMenu";
import { Prose } from "../components/Prose";
import { ResourceIcon } from "../components/resources/ResourceIcon";
import { resolveIcon } from "../components/resources/icons";
import { ScrollTable } from "../components/ScrollTable";
import {
  alert,
  change,
  cn,
  empty,
  outline,
  placeholder,
  primary,
  seg,
  segButton,
} from "../components/ui";
import { call, checkSnapshot, type Machine } from "../lib/hosts";
import { displayName, kindName } from "../lib/kinds";
import type { Snapshot } from "../lib/types";
import { place } from "../library/place";
import {
  alone,
  compareMachines,
  exported,
  find,
  named,
  same,
  unreadable,
  type Comparison,
  type Row,
  type Side,
} from "./comparison";
import { label, type Station } from "./stations";
import {
  dataCell,
  firstHeadCell,
  headCell,
  lead,
  matrix,
  rowHead,
  tableButton,
} from "./styles";
import {
  CopyReview,
  VersionReview,
  type Copy,
  type Versions,
} from "./TransferReview";

type Props = {
  /** The current machine first, then every other one. */
  machines: Machine[];
  /** Whether a harness is turned on in Settings, as in the library. */
  enabled: (harness: string) => boolean;
  /** Offered while there is no other machine to compare with. */
  add?: () => void;
  setBusy: (v: boolean) => void;
  changed: (s: Station) => void;
};

const count = (n: number) => n + (n === 1 ? " resource" : " resources");
const labelsOf = ({ station }: Side, id: string) =>
  station.data.catalog.labels[id];

export function Compare({ machines, enabled, add, setBusy, changed }: Props) {
  const [peer, setPeer] = useState<string>();
  const [found, setFound] = useState<Comparison>();
  const [view, setView] = useState("differences");
  const [query, setQuery] = useState("");
  const [picked, setPicked] = useState<string[]>([]);
  const [copy, setCopy] = useState<Copy>();
  const [versions, setVersions] = useState<Versions>();
  const [progress, setProgress] = useState("");
  const [error, setError] = useState("");
  const [done, setDone] = useState("");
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
  const other = machines.find((m) => m.alias === peer) ?? machines[1];

  async function run(doing: string, work: () => Promise<void>) {
    setBusy(true);
    setProgress(doing);
    setError("");
    setDone("");
    try {
      await work();
    } catch (e) {
      setError(String(e));
    } finally {
      setProgress("");
      setBusy(false);
    }
  }
  async function compare() {
    const next = await compareMachines([machines[0], other], enabled);
    changed(next.left.station);
    changed(next.right.station);
    setFound(next);
    setPicked([]);
  }
  const reading = `Reading ${named(machines[0])} and ${named(other)}…`;

  /** Packages hold one resource per name, so equal names go in separate ones. */
  async function startCopy(rows: Row[]) {
    const right = rows[0].state === "Left only";
    const [from, to] = right
      ? [found!.left, found!.right]
      : [found!.right, found!.left];
    const groups: Row[][] = [];
    for (const row of rows) {
      const free = groups.find(
        (g) => !g.some((r) => r.kind === row.kind && r.name === row.name),
      );
      if (free) free.push(row);
      else groups.push([row]);
    }
    const id = (row: Row) => (right ? row.left : row.right)[0];
    const packs = await Promise.all(
      groups.map(async (rows) => ({
        rows,
        pack: await exported(from, rows.map(id)),
      })),
    );
    // Suggest a collection that already holds all of them.
    const [first, ...rest] = rows.map(
      (row) => labelsOf(from, id(row))?.groups ?? [],
    );
    const group = first.find((g) => rest.every((names) => names.includes(g)));
    setCopy({ from, to, packs, group: group ?? "" });
  }
  async function addTo(to: Side, packs: unknown[], group: string) {
    let { data } = to.station;
    for (const pack of packs)
      data = checkSnapshot(
        await call<Snapshot>(to.station.machine, {
          action: "import",
          version: data.version,
          group,
          package: pack,
        }),
      );
    changed({ machine: to.station.machine, data });
  }
  async function startReview(row: Row) {
    const sides: [Side, Side] = [found!.left, found!.right];
    const packs = await Promise.all([
      exported(sides[0], row.left.slice(0, 1)),
      exported(sides[1], row.right.slice(0, 1)),
    ]);
    const replace = await Promise.all(
      sides.map(({ station }, i) =>
        call<{ review: string }>(station.machine, {
          action: "replace",
          version: station.data.version,
          ids: i ? row.right : row.left,
          package: packs[1 - i],
        }).catch((e) => ({ problem: String(e) })),
      ),
    );
    setVersions({ row, sides, packs, replace });
  }

  const message = (
    <>
      {error && (
        <p role="alert" className={alert}>
          <Prose>{error}</Prose>
        </p>
      )}
      {(progress || done) && (
        <p
          role="status"
          className={cn(change, "flex items-center gap-2.25 text-sm")}
        >
          {progress && (
            <RefreshCw className="size-3.75 animate-spin text-purple" />
          )}
          {progress || done}
        </p>
      )}
    </>
  );
  if (copy) {
    const target = named(copy.to.station.machine);
    const rows = copy.packs.flatMap((p) => p.rows);
    return (
      <>
        {message}
        <CopyReview
          copy={copy}
          back={() => {
            setCopy(undefined);
            setError("");
          }}
          apply={(group) =>
            run(`Copying to ${target}…`, async () => {
              await addTo(
                copy.to,
                copy.packs.map((p) => p.pack),
                group,
              );
              setCopy(undefined);
              await compare();
              setDone(
                `Copied ${rows.length === 1 ? rows[0].name : count(rows.length)} to the library on ${target}. Nothing is deployed yet.`,
              );
            })
          }
        />
      </>
    );
  }
  if (versions) {
    const { row, sides, packs, replace } = versions;
    return (
      <>
        {message}
        <VersionReview
          versions={versions}
          back={() => {
            setVersions(undefined);
            setError("");
          }}
          apply={(to) => {
            const { machine, data } = sides[to].station;
            void run(
              `Replacing ${displayName(row)} on ${named(machine)}…`,
              async () => {
                const next = await call<Snapshot>(machine, {
                  action: "replace",
                  version: data.version,
                  ids: to ? row.right : row.left,
                  package: packs[1 - to],
                  review: replace[to].review,
                });
                changed({ machine, data: checkSnapshot(next) });
                setVersions(undefined);
                await compare();
                setDone(
                  `Replaced ${row.name} on ${named(machine)}. You can undo this in History${machine.alias === machines[0].alias ? "" : " there"}.`,
                );
              },
            );
          }}
          add={(to) => {
            const target = named(sides[to].station.machine);
            void run(`Copying to ${target}…`, async () => {
              await addTo(sides[to], [packs[1 - to]], "");
              setVersions(undefined);
              await compare();
              setDone(
                `Added ${displayName(row)} to the library on ${target}, beside the one already there.`,
              );
            });
          }}
        />
      </>
    );
  }

  const [here, there] = [machines[0], other].map(named);
  const what = "skills, MCP servers, agents, commands and hooks";
  const controls = (
    <div className="mb-4 flex flex-wrap items-center gap-2.5">
      <span>Compare {here} with</span>
      {machines.length > 2 ? (
        <SelectField
          label="Compare with"
          className="w-auto min-w-45"
          value={other.alias}
          onChange={(alias) => {
            setPeer(alias);
            setFound(undefined);
            setDone("");
          }}
          options={machines
            .slice(1)
            .map((m) => ({ value: m.alias, label: named(m) }))}
        />
      ) : (
        <b className="-ml-1">{there}</b>
      )}
      <button
        className={found ? outline : primary}
        onClick={() => run(reading, compare)}
      >
        {found ? "Compare again" : "Compare now"}
      </button>
    </div>
  );
  if (!found)
    return (
      <>
        <p className={lead}>
          Find the {what} that differ between two machines, and copy them either
          way.
        </p>
        {controls}
        {message}
      </>
    );

  const { left, right, rows } = found;
  const only = (state: Row["state"]) => (row: Row) => row.state === state;
  const edited = (row: Row) => !alone(row) && !same(row) && !unreadable(row);
  const views = [
    {
      key: "differences",
      label: "Differences",
      test: (row: Row) => alone(row) || edited(row),
    },
    { key: "left", label: "Only on " + here, test: only("Left only") },
    { key: "right", label: "Only on " + there, test: only("Right only") },
    { key: "edited", label: "Different", test: edited },
    { key: "same", label: "Same", test: same },
    { key: "unreadable", label: "Can't compare", test: unreadable },
  ].map((v) => ({ ...v, rows: rows.filter(v.test) }));
  const shown = views.find((v) => v.key === view && v.rows.length) ?? views[0];
  const q = query.trim().toLowerCase();
  const listed = shown.rows.filter((r) =>
    (displayName(r) + " " + kindName(r.kind)).toLowerCase().includes(q),
  );
  const stateLabels: Record<Row["state"], string> = {
    "Left only": "Only on " + here,
    "Right only": "Only on " + there,
    "Left changed": "Changed on " + here,
    "Right changed": "Changed on " + there,
    Conflict: "Changed on both",
    Different: "Different",
    "In sync": "Same",
    Unavailable: "Can't compare",
  };
  const problem = (row: Row) =>
    [...row.left.map((id) => left.problems?.[id])].find(Boolean) ??
    row.right.map((id) => right.problems?.[id]).find(Boolean);
  const copyable = (row: Row) => alone(row) && !problem(row);
  const chosen = rows.filter((r) => copyable(r) && picked.includes(r.key));
  // On a list of missing resources, one button copies everything it shows.
  const offered = chosen.length
    ? chosen
    : shown.key === "left" || shown.key === "right"
      ? listed.filter(copyable)
      : [];
  const bulk = (["Left only", "Right only"] as const)
    .map((state) => offered.filter(only(state)))
    .filter((rows) => rows.length > (chosen.length ? 0 : 1));
  const places = (row: Row) => {
    const [l, r] = [
      [left, row.left],
      [right, row.right],
    ].map(([side, ids]) => {
      const item = find(side as Side, (ids as string[])[0]);
      return item && place(item, (side as Side).station.data);
    });
    if (!l || !r || l === r) return l ?? r;
    return `${l} on ${here}, ${r} on ${there}`;
  };
  return (
    <>
      {controls}
      {message}
      {[left, right]
        .filter((side) => !side.problems)
        .map(({ station: { machine } }) => (
          <p key={machine.alias} className={cn(change, "text-sm")}>
            {label(machine)} runs an older RigRune, so only skills and MCP
            servers are compared. Update it there to compare the rest.
          </p>
        ))}
      <div className="flex flex-wrap items-center gap-x-2.5 gap-y-2">
        <div
          className={cn(seg, "max-w-full flex-wrap")}
          role="group"
          aria-label="Show"
        >
          {views
            .filter((v) => v.rows.length || v === shown)
            .map((v) => (
              <button
                key={v.key}
                className={segButton}
                aria-pressed={v === shown}
                onClick={() => setView(v.key)}
              >
                {v.label}
                <span className="ml-0.5 text-muted tabular-nums">
                  {v.rows.length}
                </span>
              </button>
            ))}
        </div>
        <label className="relative m-0 block max-w-65 flex-[1_1_130px] font-normal">
          <Search className="pointer-events-none absolute top-1/2 left-2.5 size-3.75 -translate-y-1/2 text-muted" />
          <input
            type="search"
            className="pl-8"
            aria-label="Filter resources"
            placeholder="Filter resources"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
        </label>
        <div className="ml-auto flex flex-wrap gap-2">
          {bulk.map((rows) => (
            <button
              key={rows[0].state}
              className={chosen.length ? primary : outline}
              onClick={() =>
                run("Reading the files to copy…", () => startCopy(rows))
              }
            >
              Copy {chosen.length ? rows.length : "all " + rows.length} to{" "}
              {rows[0].state === "Left only" ? there : here}
            </button>
          ))}
        </div>
      </div>
      {listed.length ? (
        <ScrollTable
          table={{ className: matrix }}
          head={
            <tr>
              <th className={cn(firstHeadCell, "w-2/5 max-w-none border-r-0")}>
                Name
              </th>
              <th className={headCell}>Type</th>
              <th className={headCell}>Status</th>
              <th className={headCell}>
                <span className="sr-only">Action</span>
              </th>
            </tr>
          }
        >
          <tbody>
            {listed.map((row) => {
              const side = row.left.length ? left : right;
              const item = find(side, row.left[0] ?? row.right[0])!;
              const { catalog } = side.station.data;
              const reason = problem(row);
              return (
                <tr key={row.key}>
                  <th
                    className={cn(
                      rowHead,
                      "max-w-0 border-r-0 border-line py-2",
                    )}
                  >
                    <label className="m-0! flex! items-center gap-2.5">
                      <input
                        type="checkbox"
                        className={cn(
                          "flex-none",
                          !copyable(row) && "invisible",
                        )}
                        disabled={!copyable(row)}
                        aria-label={"Select " + displayName(row)}
                        checked={picked.includes(row.key)}
                        onChange={() =>
                          setPicked(
                            picked.includes(row.key)
                              ? picked.filter((key) => key !== row.key)
                              : [...picked, row.key],
                          )
                        }
                      />
                      <ResourceIcon
                        kind={row.kind}
                        icon={resolveIcon(item, catalog)}
                        color={catalog.labels[item.id]?.icon_color}
                      />
                      <span className="min-w-0">
                        <span
                          className="block truncate"
                          title={displayName(row)}
                        >
                          {displayName(row)}
                        </span>
                        <small
                          className="block truncate font-normal"
                          title={item.path}
                        >
                          {places(row)}
                        </small>
                      </span>
                    </label>
                  </th>
                  <td
                    className={cn(
                      dataCell,
                      "px-3.5 text-xs text-muted first-of-type:pl-3.5",
                    )}
                  >
                    {kindName(row.kind)}
                  </td>
                  <td className={cn(dataCell, "px-3.5")}>
                    {stateLabels[row.state]}
                    {reason && (
                      <small className="block max-w-80 whitespace-normal">
                        <Prose>{reason}</Prose>
                      </small>
                    )}
                  </td>
                  <td className={cn(dataCell, "w-44")}>
                    {copyable(row) ? (
                      <button
                        className={tableButton}
                        aria-label={`Copy ${displayName(row)} to ${row.left.length ? there : here}`}
                        onClick={() =>
                          run("Reading the files to copy…", () =>
                            startCopy([row]),
                          )
                        }
                      >
                        Copy to {row.left.length ? there : here}
                      </button>
                    ) : (
                      edited(row) && (
                        <button
                          className={tableButton}
                          aria-label={"Review " + displayName(row)}
                          onClick={() =>
                            run(
                              `Reading both versions of ${displayName(row)}…`,
                              () => startReview(row),
                            )
                          }
                        >
                          Review
                        </button>
                      )
                    )}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </ScrollTable>
      ) : (
        <p className={cn(change, placeholder)}>
          {q
            ? "No resources match."
            : `Everything RigRune can compare is the same on ${here} and ${there}.`}
        </p>
      )}
    </>
  );
}
