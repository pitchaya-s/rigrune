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
import { toggle, type Assignment } from "../lib/types";
import { describe } from "./DeploymentLocations";
import { rowKey, type Row } from "./stations";
import { card } from "./styles";

export const staging = {
  enable: "Enable",
  disable: "Disable",
  refresh: "Update",
};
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
  return (
    <div
      className={cn(
        "z-4 mt-4 flex flex-wrap items-center gap-x-3 gap-y-2 rounded-2xl border border-line bg-surface py-2.5 pr-3 pl-4 shadow-[0_8px_28px_color-mix(in_srgb,var(--shade)_12%,transparent)] dark:shadow-[0_8px_28px_#0006]",
        rows.length > 0 && "sticky bottom-3 z-5",
      )}
    >
      <h2 className="m-0 flex items-center gap-2 text-md">
        Staged changes
        <em key={rows.length} className="inline-block motion-full:animate-tick">
          {rows.length}
        </em>
      </h2>
      <span className="min-w-0 flex-[1_1_200px] overflow-hidden text-[12.5px] text-ellipsis whitespace-nowrap text-muted">
        {rows.length
          ? rows
              .map(
                (r) =>
                  staging[r.action] +
                  " " +
                  r.target.group +
                  " → " +
                  r.target.harness +
                  " · " +
                  describe({
                    station: r.station,
                    project: r.target.project,
                    key: "",
                  }),
              )
              .join(" · ")
          : "Select a cell to stage a change, or drag across several. Nothing changes until you review and apply."}
      </span>
      {rows.length > 0 && (
        <>
          <button aria-expanded={details} onClick={() => setDetails(!details)}>
            {details ? "Hide options" : "Options"}
          </button>
          <button onClick={clear}>Clear all</button>
        </>
      )}
      <button className={primary} disabled={!rows.length} onClick={preview}>
        {rows.length
          ? "Review " +
            rows.length +
            (rows.length === 1 ? " destination" : " destinations")
          : "Review changes"}
      </button>
      {details && rows.length > 0 && (
        <div className="grid max-h-[min(40vh,360px)] basis-full gap-2.5 overflow-auto">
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
            return (
              <div key={key} className={card}>
                <div className="flex flex-wrap items-center justify-between gap-2.5">
                  <b className="mr-auto inline-flex items-center gap-2 text-sm font-semibold">
                    <HarnessLogo name={target.harness} />
                    {target.group} · {target.harness} ·{" "}
                    {describe({
                      station: row.station,
                      project: target.project,
                      key,
                    })}
                  </b>
                  {active ? (
                    <SelectField
                      label="Assignment action"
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
                        { value: "disable", label: "Disable" },
                        { value: "refresh", label: "Update" },
                      ]}
                    />
                  ) : (
                    <span className="inline-flex h-6 items-center rounded-sm bg-pale px-2 text-xs font-semibold text-purple">
                      Enable
                    </span>
                  )}
                  <button className="shrink-0" onClick={() => update(key)}>
                    Remove
                  </button>
                </div>
                {row.action !== "disable" && (
                  <>
                    <details className={cn(memberList, "mt-2.5")}>
                      <summary className={memberSummary}>
                        Customize members ·{" "}
                        {omit.length
                          ? omit.length +
                            (omit.length === 1 ? " exclusion" : " exclusions")
                          : "all included"}
                      </summary>
                      {Object.keys(data.memberships[target.group]).map((id) => (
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
                          <span>{resources.get(id)?.name ?? id}</span>
                          <small>{resources.get(id)?.kind ?? "Missing"}</small>
                        </label>
                      ))}
                    </details>
                    {!active?.expires && (
                      <label className={cn(adoptLabel, "[&_input]:mr-2")}>
                        <input
                          type="checkbox"
                          checked={row.adopt}
                          onChange={() =>
                            update(key, { ...row, adopt: !row.adopt })
                          }
                        />
                        Manage existing entries here. Adopted skill folders move
                        into the library and use symlinks.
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
