import { CollectionFolder } from "../components/CollectionFolder";
import {
  cn,
  danger,
  line,
  outline,
  primary,
  seg,
  segButton,
} from "../components/ui";
import { FilterMenu } from "../components/FilterMenu";
import {
  BookMarked,
  Pencil,
  Share2,
  Folder,
  ListChecks,
  Combine,
  Power,
  ListFilter,
  Trash2,
} from "lucide-react";
import { type Open, type Navigate, short, all } from "../app/navigation";
import {
  type Snapshot,
  type Resource,
  type Catalog,
  type Target,
  type Assignment,
} from "../lib/types";

import { useHarnesses } from "../settings/preferences";
import { readersAt } from "./organization";
import { HarnessLogo } from "../components/harnesses/HarnessLogo";

import { AssignmentRow } from "../deploy/Activation";

const iconAction = "text-muted hover:text-ink";

export function LibraryToolbar({
  snapshot,
  group,
  view,
  subset,
  inboxItems,
  open,
  save,
  navigate,
  setValue,
  groupAssignments,
  showSwitch,
  kind,
  setKind,
  setSelected,
  setLocation,
  filter,
  setFilter,
  displayedLocation,
}: {
  snapshot: Snapshot;
  group: string;
  view: string;
  subset: Resource[];
  inboxItems: Resource[];
  open: Open;
  save: (edit: (c: Catalog) => void, after?: () => void) => void;
  navigate: Navigate;
  setValue: (s: string) => void;
  groupAssignments: Assignment[];
  showSwitch: (t: Target) => void;
  kind: string;
  setKind: (v: string) => void;
  setSelected: (ids: string[]) => void;
  setLocation: (v: string) => void;
  filter: string;
  setFilter: (v: string) => void;
  displayedLocation: string;
}) {
  const {
    home,
    memberships,
    catalog: c,
    inventory: { items },
  } = snapshot;
  const { compare, preferred } = useHarnesses(snapshot.harnesses);
  return (
    <>
      <div
        className={cn(
          line,
          "flex-wrap gap-4 px-6.5 pt-5.5 pb-4 max-[1150px]:px-3.5",
        )}
      >
        <h1>
          {group || (view.startsWith("saved:") ? view.slice(6) : view)}
          <em>{subset.length}</em>
        </h1>
        <div className="flex flex-wrap items-center gap-2.25">
          {!!inboxItems.length && (
            <button className={primary} onClick={() => open("suggest")}>
              <ListChecks />
              Suggest collections
            </button>
          )}
          {!group &&
            (view.startsWith("saved:") ? (
              <button
                title="Delete saved filter"
                aria-label="Delete saved filter"
                className={cn(outline, danger)}
                onClick={() =>
                  save(
                    (d) => {
                      delete d.filters[view.slice(6)];
                    },
                    () => navigate(all),
                  )
                }
              >
                <Trash2 />
                Delete filter
              </button>
            ) : (
              <button
                title="Save current search"
                className={outline}
                onClick={() => open("filter")}
              >
                <BookMarked />
                Save filter
              </button>
            ))}
          {group && (
            <>
              <div className="mr-0.5 flex items-center gap-0.5 border-r border-line pr-2">
                <button
                  title="Change folder color"
                  aria-label="Change folder color"
                  onClick={() => open("folderColor")}
                >
                  <CollectionFolder name={group} catalog={c} />
                </button>
                <button
                  className={iconAction}
                  title="Rename collection"
                  aria-label="Rename collection"
                  onClick={() => {
                    open("rename");
                    setValue(group);
                  }}
                >
                  <Pencil />
                </button>
                <button
                  className={iconAction}
                  title="Compose collection"
                  aria-label="Compose collection"
                  onClick={() => open("composition")}
                >
                  <Combine />
                </button>
                <button
                  className={iconAction}
                  title="Share collection"
                  aria-label="Share collection"
                  onClick={() => open("share")}
                >
                  <Share2 />
                </button>
                <button
                  title="Delete collection"
                  aria-label="Delete collection"
                  className={cn(iconAction, danger)}
                  onClick={() => open("remove")}
                >
                  <Trash2 />
                </button>
              </div>
              <button
                className={outline}
                onClick={() =>
                  showSwitch(
                    groupAssignments[0]?.target ?? {
                      group,
                      harness: preferred,
                      project: null,
                    },
                  )
                }
              >
                <Power />
                Manage activation
              </button>
            </>
          )}
        </div>
      </div>
      {!!group && groupAssignments.length > 0 && (
        <div className="mx-6.5 mt-0 mb-4 max-h-33 flex-none overflow-auto rounded-xl bg-bg">
          {groupAssignments.map((a) => (
            <AssignmentRow
              key={JSON.stringify(a.target)}
              assignment={a}
              memberships={memberships}
              open={showSwitch}
              className="hover:bg-pale"
            />
          ))}
        </div>
      )}
      <div
        className={cn(
          line,
          "flex-wrap gap-2.5 px-6.5 pt-0 pb-4 max-[1150px]:px-3.5",
        )}
      >
        <div className={seg}>
          {["All", "Skill", "MCP"].map((k) => (
            <button
              key={k}
              className={segButton}
              aria-pressed={kind === k}
              onClick={() => {
                setKind(k);
                setSelected([]);
              }}
            >
              {k === "Skill"
                ? "Skills"
                : k === "MCP"
                  ? "MCP servers"
                  : "All types"}
            </button>
          ))}
          <FilterMenu
            label="Other resource types"
            value={["All", "Skill", "MCP"].includes(kind) ? "" : kind}
            options={[
              { value: "", label: "More" },
              ...[...new Set(items.map((i) => i.kind))]
                .filter((k) => !["MCP", "Skill"].includes(k))
                .map((value) => ({ value, label: value })),
            ]}
            onChange={(value) => {
              setSelected([]);
              setKind(value || "All");
            }}
          />
        </div>
        <div className="flex max-w-[330px] min-w-0 gap-2">
          <FilterMenu
            icon={Folder}
            label="Filter by scope"
            value={displayedLocation}
            disabled={
              !!(
                view.startsWith("saved:") && c.filters[view.slice(6)]?.location
              )
            }
            options={[
              { value: "", label: "All scopes" },
              { value: "Home", label: "Home" },
              { value: "Source", label: "Sources" },
              { value: "Managed", label: "Managed" },
              { value: "Paused", label: "Paused" },
              ...c.projects.map((value) => ({
                value,
                label: short(value, home),
              })),
            ]}
            onChange={(value) => {
              setLocation(value);
              setFilter("");
              setSelected([]);
            }}
          />
          <FilterMenu
            icon={ListFilter}
            label="Filter by reader"
            value={filter}
            options={[
              { value: "", label: "All readers" },
              ...[
                ...new Set(
                  items.flatMap((r) => readersAt(r, displayedLocation)),
                ),
              ]
                .sort(compare)
                .map((value) => ({
                  value,
                  label: value,
                  icon: <HarnessLogo name={value} />,
                })),
            ]}
            onChange={(value) => {
              setFilter(value);
              setSelected([]);
            }}
          />
        </div>
      </div>
    </>
  );
}
