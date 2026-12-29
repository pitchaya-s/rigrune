import {
  cn,
  danger,
  gutter,
  headerText,
  outline,
  toolbar,
} from "../components/ui";
import { Filter } from "../components/FilterMenu";
import { SearchBox } from "../components/SearchBox";
import { BookMarked, LayoutGrid, Trash2 } from "lucide-react";
import { MenuButton } from "../components/ContextMenu";
import { short, all } from "../app/navigation";
import type { LibraryWorkspace } from "../app/useLibraryWorkspace";
import { useHarnesses } from "../settings/preferences";
import { kindOptions, readersAt, toggleChoice } from "./organization";
import { HarnessLogo, HarnessLogos } from "../components/harnesses/HarnessLogo";

type Props = { model: LibraryWorkspace };

// The sidebar's collection menu, minus what the header already offers.
export function CollectionActions({ model }: Props) {
  const {
    group,
    actions: { collectionMenu },
  } = model;
  const items = collectionMenu(group).filter(
    (item) =>
      typeof item === "string" ||
      !("label" in item) ||
      !["Open", "Deploy…"].includes(item.label),
  );
  return (
    <MenuButton
      label="Collection actions"
      menu={"Collection " + group}
      items={items[0] === "separator" ? items.slice(1) : items}
    />
  );
}

/** Deploys the open collection, or shows where it already is. */
export function DeployCollection({ model }: Props) {
  const {
    snapshot,
    group,
    actions: { groupAssignments, showSwitch },
  } = model;
  const { preferred } = useHarnesses(snapshot.harnesses);
  const active = groupAssignments.length > 0;
  const label = active ? "Deployed" : "Deploy";
  return (
    <button
      className={cn(
        outline,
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
          : "Choose where to deploy this collection"
      }
      aria-label={active ? label : "Deploy " + group}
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
      <LayoutGrid />
      <span className={headerText}>{label}</span>
    </button>
  );
}

/** Keeps the filters as a view in the sidebar, or deletes that view. */
function SavedFilter({ model }: Props) {
  const {
    filters: { view, query, kinds, locations, readers },
    dialogs: { open },
    actions: { save, navigate },
  } = model;
  if (view.startsWith("saved:"))
    return (
      <button
        title="Delete saved filter"
        aria-label="Delete saved filter"
        className={cn(danger, "ml-auto text-muted")}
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
    );
  // There is nothing to save until something narrows the list.
  if (!query && !kinds.length && !locations.length && !readers.length)
    return null;
  return (
    <button
      title="Save filter"
      aria-label="Save filter"
      className="ml-auto text-muted hover:text-ink"
      onClick={() => open("filter")}
    >
      <BookMarked />
      Save filter
    </button>
  );
}

export function LibraryToolbar({ model }: Props) {
  const {
    snapshot,
    filters: {
      view,
      query,
      setQuery,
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
  const known = [
    ...scopes,
    // A saved filter can name a project that isn't registered anymore.
    ...displayedLocations
      .filter((value) => !scopes.some((s) => s.value === value))
      .map((value) => ({ value, label: short(value, home) })),
  ];
  return (
    <div className={cn(toolbar, gutter)}>
      <SearchBox
        label="Search resources, tags, paths"
        placeholder="Search resources"
        value={query}
        onChange={(value) => {
          setQuery(value);
          setSelected([]);
        }}
      />
      <Filter
        name="Type"
        label="Filter by type"
        selected={kinds}
        options={[
          { value: "", label: "All types" },
          ...kindOptions(items, kinds),
        ]}
        onChange={(value) => {
          setKinds(toggleChoice(kinds, value));
          setSelected([]);
        }}
      />
      <Filter
        name="Harness"
        label="Filter by harness"
        selected={readers}
        captionIcon
        caption={
          readers.length === 1 ? (
            <span className="flex items-center gap-1.75">
              <HarnessLogo name={readers[0]} />
              {readers[0]}
            </span>
          ) : (
            <HarnessLogos names={[...readers].sort(compare)} />
          )
        }
        options={[
          { value: "", label: "All harnesses" },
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
      <Filter
        name="Scope"
        label="Filter by scope"
        selected={displayedLocations}
        disabled={
          !!(view.startsWith("saved:") && c.filters[view.slice(6)]?.location)
        }
        options={[{ value: "", label: "All scopes" }, ...known]}
        onChange={(value) => {
          setLocations(toggleChoice(displayedLocations, value));
          setSelected([]);
        }}
      />
      <SavedFilter model={model} />
    </div>
  );
}
