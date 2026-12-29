import { nameOf } from "../lib/kinds";
import { SelectField } from "../components/FilterMenu";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";
import { MemberIcon } from "../components/resources/ResourceIcon";
import {
  adopt as adoptLabel,
  cn,
  member,
  members as memberList,
  memberSummary,
  primary,
} from "../components/ui";
import { short } from "../app/navigation";
import { toggle, type Assignment } from "../lib/types";
import { adoptable } from "./destinations";
import { leafOf } from "../lib/collections";
import { inSentence } from "../lib/hosts";
import { rowKey, type Row } from "./stations";
import { stagedBar } from "./styles";

export const staging = {
  enable: "Deploy",
  disable: "Remove",
  refresh: "Update",
};
const list = new Intl.ListFormat("en");
const towards = { enable: "to", disable: "from", refresh: "for" };
/** What is staged, with the harnesses of a collection together. */
function summary(rows: Row[], place: (row: Row) => string) {
  const all = new Map<string, Row[]>();
  for (const row of rows) {
    const key = JSON.stringify([row.action, row.target.group, place(row)]);
    all.set(key, [...(all.get(key) ?? []), row]);
  }
  return [...all.values()]
    .map(
      (same) =>
        `${staging[same[0].action]} ${leafOf(same[0].target.group)} ${towards[same[0].action]} ${list.format(same.map((r) => r.target.harness))}${place(same[0])}`,
    )
    .join(", ");
}

export function StagedChanges({
  rows,
  index,
  update,
  preview,
  details,
  setDetails,
  clear,
}: {
  rows: Row[];
  index: Map<string, Assignment>;
  update: (key: string, row?: Row) => void;
  preview: () => void;
  details: boolean;
  setDetails: (v: boolean) => void;
  clear: () => void;
}) {
  const several = rows.some((r) => r.station !== rows[0].station);
  // Where a row goes, named only as far as the rows differ.
  const place = ({ target, station }: Row) =>
    (target.project ? " in " + short(target.project, station.data.home) : "") +
    (several ? " on " + inSentence(station.machine.alias) : "");
  return (
    <div className={stagedBar}>
      <h2 className="m-0 flex items-center gap-2 text-md">
        Staged changes
        <em key={rows.length} className="inline-block motion-full:animate-tick">
          {rows.length}
        </em>
      </h2>
      <span className="min-w-0 flex-[1_1_200px] overflow-hidden text-xs text-ellipsis whitespace-nowrap text-muted">
        {summary(rows, place)}
      </span>
      <button aria-expanded={details} onClick={() => setDetails(!details)}>
        {details ? "Hide options" : "Options"}
      </button>
      <button onClick={clear}>Clear all</button>
      <button className={primary} onClick={preview}>
        Review {rows.length}{" "}
        {rows.length === 1 ? "destination" : "destinations"}
      </button>
      {details && (
        <div className="max-h-[min(40vh,360px)] basis-full divide-y divide-line overflow-auto border-t border-line">
          {rows.map((row) => {
            const {
              station: { machine, data },
              target,
            } = row;
            const key = rowKey(machine, target);
            const active = index.get(key);
            const resources = new Map(
              data.inventory.items.map((i) => [i.id, i]),
            );
            const omit = row.exclude ?? [];
            const ids = Object.keys(data.memberships[target.group]);
            return (
              <div key={key} className="py-2.5">
                <div className="flex flex-wrap items-center justify-between gap-2.5">
                  <span className="mr-auto inline-flex items-center gap-2">
                    <HarnessLogo name={target.harness} />
                    <span>
                      <b>{target.group}</b> {towards[row.action]}{" "}
                      {target.harness}
                      <span className="text-muted">
                        {place(row) || " in Home"}
                      </span>
                    </span>
                  </span>
                  {active && (
                    <SelectField
                      label="Change"
                      className="h-8 w-auto max-w-62.5 text-xs"
                      value={row.action}
                      onChange={(next) =>
                        update(key, {
                          ...row,
                          action: next as Row["action"],
                          adopt: false,
                        })
                      }
                      options={[
                        { value: "disable", label: "Remove" },
                        { value: "refresh", label: "Update" },
                      ]}
                    />
                  )}
                  <button className="shrink-0" onClick={() => update(key)}>
                    Unstage
                  </button>
                </div>
                {row.action !== "disable" && (
                  <>
                    <details className={cn(memberList, "mt-2.5")}>
                      <summary className={memberSummary}>
                        {omit.length
                          ? `${ids.length - omit.length} of ${ids.length} resources`
                          : ids.length === 1
                            ? "1 resource"
                            : `All ${ids.length} resources`}
                      </summary>
                      {ids.map((id) => (
                        <label
                          key={id}
                          className={cn(member, "my-1.5")}
                          title={id}
                        >
                          <input
                            type="checkbox"
                            checked={!omit.includes(id)}
                            onChange={() =>
                              update(key, {
                                ...row,
                                exclude: toggle(omit, id),
                                adopt: false,
                              })
                            }
                          />
                          <MemberIcon
                            item={resources.get(id)}
                            catalog={data.catalog}
                          />
                          <span>{nameOf(resources, id)}</span>
                          <small>{resources.get(id)?.kind ?? "Missing"}</small>
                        </label>
                      ))}
                    </details>
                    {!active?.expires && adoptable(data, target, omit) && (
                      <label className={cn(adoptLabel, "[&_input]:mr-2")}>
                        <input
                          type="checkbox"
                          checked={row.adopt}
                          onChange={() =>
                            update(key, { ...row, adopt: !row.adopt })
                          }
                        />
                        Also manage what is already here. Skill folders move
                        into the library with a link in their place.
                      </label>
                    )}
                  </>
                )}
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
