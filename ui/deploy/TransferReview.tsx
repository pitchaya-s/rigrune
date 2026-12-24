import { ArrowLeft } from "lucide-react";
import { useState, type ReactNode } from "react";
import { CollectionField } from "../components/CollectionChoice";
import { FileDifferences } from "../components/FileDifferences";
import { Prose } from "../components/Prose";
import { ResourceIcon } from "../components/resources/ResourceIcon";
import { resolveIcon } from "../components/resources/icons";
import { change, cn, goBack, primary, seg, segButton } from "../components/ui";
import { displayName, kindName } from "../lib/kinds";
import { place } from "../library/place";
import {
  changes,
  files,
  find,
  named,
  type Pack,
  type Row,
  type Side,
} from "./comparison";
import { buttons, lead } from "./styles";

/** Resources that are missing on `to`, in packages that can go there. */
export type Copy = {
  from: Side;
  to: Side;
  packs: { rows: Row[]; pack: Pack }[];
  group: string;
};
/** One resource with different contents on the two machines. */
export type Versions = {
  row: Row;
  /** Index 0 is the left machine. */
  sides: [Side, Side];
  packs: [Pack, Pack];
  /** Replacing the copy on that side, or why it can't be replaced. */
  replace: { review?: string; problem?: string }[];
};

function Back({ onClick }: { onClick: () => void }) {
  return (
    <button className={goBack} onClick={onClick}>
      <ArrowLeft />
      Back to comparison
    </button>
  );
}

export function Footer({ children }: { children: ReactNode }) {
  return (
    <div
      className={cn(
        buttons,
        "sticky -bottom-10 z-1 mt-4.5 -mb-10 justify-end border-t border-line bg-surface py-3",
      )}
    >
      {children}
    </div>
  );
}

/** One resource and its files, which are only drawn while they are open. */
function Contents({
  row,
  pack,
  from,
  initial,
}: {
  row: Row;
  pack: Pack;
  from: Side;
  initial: boolean;
}) {
  const [open, setOpen] = useState(initial);
  const contents = files(pack, row.kind, row.name);
  const n = Object.keys(contents).length;
  const item = find(from, row.left[0] ?? row.right[0])!;
  return (
    <details
      open={initial}
      onToggle={(e) => setOpen(e.currentTarget.open)}
      className="border-b border-line last:border-0"
    >
      <summary className="px-3 py-2">
        <ResourceIcon
          kind={row.kind}
          icon={resolveIcon(item, from.station.data.catalog)}
          color={from.station.data.catalog.labels[item.id]?.icon_color}
          className="size-7 rounded-md"
        />
        <span className="min-w-0 truncate">{displayName(row)}</span>
        <small className="min-w-0 truncate font-normal" title={item.path}>
          {place(item, from.station.data)}
        </small>
        <small className="ml-auto flex-none font-normal">
          {n > 1 ? n + " files" : kindName(row.kind)}
        </small>
      </summary>
      {open && (
        <FileDifferences
          files={changes(undefined, contents)}
          className="rounded-none border-x-0 border-b-0"
        />
      )}
    </details>
  );
}

export function CopyReview({
  copy: { from, to, packs, ...copy },
  back,
  apply,
}: {
  copy: Copy;
  back: () => void;
  apply: (group: string) => void;
}) {
  const [group, setGroup] = useState(copy.group);
  const rows = packs
    .flatMap((p) => p.rows.map((row) => ({ row, ...p })))
    .sort((a, b) => a.row.name.localeCompare(b.row.name));
  const target = named(to.station.machine);
  const what =
    rows.length === 1 ? displayName(rows[0].row) : rows.length + " resources";
  return (
    <>
      <Back onClick={back} />
      <h2>
        Copy {what} to {target}
      </h2>
      <p className={lead}>
        {rows.length === 1 ? "It goes" : "They go"} into the library on {target}{" "}
        and nothing is deployed. Look through the files for passwords and
        private details first, because all of it is copied.
      </p>
      <div className="mb-4 w-72">
        <CollectionField
          optional
          catalog={to.station.data.catalog}
          value={group}
          choose={setGroup}
        />
      </div>
      <div className="overflow-hidden rounded-xl border border-line">
        {rows.map(({ row, pack }) => (
          <Contents
            key={row.key}
            row={row}
            pack={pack}
            from={from}
            initial={rows.length === 1}
          />
        ))}
      </div>
      <Footer>
        <button className={primary} onClick={() => apply(group.trim())}>
          Copy to {target}
        </button>
      </Footer>
    </>
  );
}

export function VersionReview({
  versions: { row, sides, packs, replace },
  back,
  apply,
  add,
}: {
  versions: Versions;
  back: () => void;
  apply: (to: number) => void;
  /** Keeps the copy that can't be replaced and adds the other one. */
  add: (to: number) => void;
}) {
  // Update the side that stayed the same, or offer this machine's version.
  const [to, setTo] = useState(row.state === "Right changed" ? 0 : 1);
  const names = sides.map((side) => named(side.station.machine));
  const contents = packs.map((pack) => files(pack, row.kind, row.name));
  const { problem } = replace[to];
  const old = find(sides[to], (to ? row.right : row.left)[0])!;
  const copies = (to ? row.right : row.left).length;
  return (
    <>
      <Back onClick={back} />
      <h2>{displayName(row)}</h2>
      <p className={lead}>
        {row.state === "Conflict"
          ? `It changed on both ${names[0]} and ${names[1]} since they last matched. Replacing either one loses its changes.`
          : row.state === "Different"
            ? `The copies on ${names[0]} and ${names[1]} are different.`
            : `It changed on ${names[row.state === "Right changed" ? 1 : 0]} since both machines last matched.`}
      </p>
      <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
        <div className={cn(seg, "w-max")} role="group" aria-label="Use">
          {names.map((name, i) => (
            <button
              key={i}
              className={segButton}
              aria-pressed={to !== i}
              onClick={() => setTo(1 - i)}
            >
              Use the one on {name}
            </button>
          ))}
        </div>
        <small className="min-w-0 wrap-anywhere">
          {problem ? "Differs from " : "Replaces "}
          {place(old, sides[to].station.data)} on {names[to]}
          {copies > 1 && ` and ${copies - 1} more`}
        </small>
      </div>
      {problem && (
        <p className={cn(change, "my-3")}>
          <Prose>{problem.replace(/\.?$/, ".")}</Prose> You can add this version
          to the library on {names[to]} instead.
        </p>
      )}
      <FileDifferences
        files={changes(contents[to], contents[1 - to])}
        className="mt-3"
      />
      <Footer>
        {problem ? (
          <button className={primary} onClick={() => add(to)}>
            Add to the library on {names[to]}
          </button>
        ) : (
          <button className={primary} onClick={() => apply(to)}>
            Replace on {names[to]}
          </button>
        )}
      </Footer>
    </>
  );
}
