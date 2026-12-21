import { cn, danger, line, outline } from "../components/ui";
import { FilterMenu } from "../components/FilterMenu";
import { TypeFilter } from "../components/TypeFilter";
import { useState } from "react";
import {
  BookMarked,
  Folder,
  Power,
  ListFilter,
  Trash2,
  Ellipsis,
} from "lucide-react";
import { ContextMenu, type MenuAnchor } from "../components/ContextMenu";
import { short, all } from "../app/navigation";
import type { LibraryWorkspace } from "../app/useLibraryWorkspace";
import { useHarnesses } from "../settings/preferences";
import { kindOptions, readersAt, toggleChoice } from "./organization";
import { HarnessLogo, HarnessLogos } from "../components/harnesses/HarnessLogo";

const iconAction = "text-muted hover:text-ink";

type Props = { model: LibraryWorkspace };

// The sidebar's collection menu, minus what the header already offers.
export function CollectionActions({ model }: Props) {
  const {
    group,
    actions: { collectionMenu },
  } = model;
  const [at, setAt] = useState<MenuAnchor>();
  const items = collectionMenu(group).filter(
    (item) =>
      typeof item === "string" ||
      !("label" in item) ||
      !["Open", "Activate"].includes(item.label),
  );
  return (
    <>
      <button
        className={iconAction}
        title="Collection actions"
        aria-label="Collection actions"
        aria-haspopup="menu"
        aria-expanded={!!at}
        onClick={(e) => {
          const r = e.currentTarget.getBoundingClientRect();
          setAt(at ? undefined : { x: r.left, y: r.bottom + 4 });
        }}
      >
        <Ellipsis />
      </button>
      {at && (
        <ContextMenu
          label={"Collection " + group}
          at={at}
          items={items[0] === "separator" ? items.slice(1) : items}
          onClose={() => setAt(undefined)}
        />
      )}
    </>
  );
}

export function LibraryAction({ model }: Props) {
  const {
    snapshot,
    group,
    filters: { view },
    dialogs: { open },
    actions: { save, navigate, groupAssignments, showSwitch },
  } = model;
  const { preferred } = useHarnesses(snapshot.harnesses);
  if (group) {
    const active = groupAssignments.length > 0;
    const label = active ? "Activated" : "Activate";
    return (
      <button
        className={cn(
          outline,
          "@max-[720px]:px-2",
          active &&
            "border-green/25 bg-mint text-green hover:border-green/50 hover:bg-mint",
        )}
        title={
          active
            ? groupAssignments
                .map(
                  ({ target }) =>
                    target.harness +
                    " · " +
                    (target.project
                      ? short(target.project, snapshot.home)
                      : "Home"),
                )
                .join("\n")
            : label
        }
        aria-label={label}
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
        <span className="@max-[490px]:hidden">{label}</span>
      </button>
    );
  }
  return view.startsWith("saved:") ? (
    <button
      title="Delete saved filter"
      aria-label="Delete saved filter"
      className={cn(outline, danger, "@max-[720px]:px-2")}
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
      <span className="@max-[720px]:hidden">Delete filter</span>
    </button>
  ) : (
    <button
      title="Save filter"
      aria-label="Save filter"
      className={cn(outline, "@max-[720px]:px-2")}
      onClick={() => open("filter")}
    >
      <BookMarked />
      <span className="@max-[500px]:hidden">Save filter</span>
    </button>
  );
}

export function LibraryToolbar({ model }: Props) {
  const {
    snapshot,
    filters: {
      view,
      kinds,
      setKinds,
      setLocations,
      readers,
      setReaders,
      displayedLocations,
    },
    selection: { setSelected },
  } = model;
  const {
    home,
    catalog: c,
    inventory: { items },
  } = snapshot;
  const { compare } = useHarnesses(snapshot.harnesses);
  const scopes = [
    { value: "Home", label: "Home" },
    { value: "Source", label: "Sources" },
    { value: "Managed", label: "Managed" },
    { value: "Paused", label: "Paused" },
    ...c.projects.map((value) => ({ value, label: short(value, home) })),
  ];
  const scopeLabel = (value: string) =>
    scopes.find((s) => s.value === value)?.label ?? short(value, home);
  return (
    <>
      <div
        className={cn(
          line,
          "flex-wrap gap-2.5 px-6.5 py-4 max-[1150px]:px-3.5",
        )}
      >
        <TypeFilter
          options={kindOptions(items, kinds)}
          selected={kinds}
          onChange={(next) => {
            setKinds(next);
            setSelected([]);
          }}
        />
        <div className="flex max-w-[330px] min-w-0 gap-2">
          <FilterMenu
            icon={Folder}
            label="Filter by scope"
            value=""
            selected={displayedLocations.length ? displayedLocations : [""]}
            caption={
              <span title={displayedLocations.map(scopeLabel).join(", ")}>
                {displayedLocations.length === 0
                  ? "All scopes"
                  : displayedLocations.length === 1
                    ? scopeLabel(displayedLocations[0])
                    : displayedLocations.length + " scopes"}
              </span>
            }
            disabled={
              !!(
                view.startsWith("saved:") && c.filters[view.slice(6)]?.location
              )
            }
            options={[{ value: "", label: "All scopes" }, ...scopes]}
            onChange={(value) => {
              setLocations(toggleChoice(displayedLocations, value));
              setSelected([]);
            }}
          />
          <FilterMenu
            icon={ListFilter}
            label="Filter by reader"
            value=""
            selected={readers.length ? readers : [""]}
            captionIcon={readers.length > 0}
            caption={
              readers.length === 0 ? (
                "All readers"
              ) : readers.length === 1 ? (
                <span className="flex items-center gap-1.75">
                  <HarnessLogo name={readers[0]} />
                  {readers[0]}
                </span>
              ) : (
                <HarnessLogos names={[...readers].sort(compare)} />
              )
            }
            options={[
              { value: "", label: "All readers" },
              ...[
                ...new Set([
                  ...items.flatMap((r) => readersAt(r, displayedLocations)),
                  // Keep choices visible after a scope change, so they can be cleared.
                  ...readers,
                ]),
              ]
                .sort(compare)
                .map((value) => ({
                  value,
                  label: value,
                  icon: <HarnessLogo name={value} />,
                })),
            ]}
            onChange={(value) => {
              setReaders(toggleChoice(readers, value));
              setSelected([]);
            }}
          />
        </div>
      </div>
    </>
  );
}
