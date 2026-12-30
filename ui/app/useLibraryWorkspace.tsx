import {
  Combine,
  FolderCode,
  FolderInput,
  FolderOpen,
  Palette,
  Pencil,
  Pin,
  PinOff,
  LayoutGrid,
  Share2,
  Trash2,
} from "lucide-react";
import React, { useState } from "react";
import { type MenuItem } from "../components/ContextMenu";
import {
  leafOf,
  sortCollections,
  type CollectionSort,
} from "../lib/collections";
import { libraryView } from "../lib/harnesses";
import { remember } from "../lib/remember";
import {
  belongs,
  type Catalog,
  type Labels,
  type Resource,
  type Snapshot,
  type Target,
} from "../lib/types";
import type { Activity } from "../library/activity";
import { libraryIndex } from "../library/libraryIndex";
import {
  editLabels,
  joinActivity,
  joinServers,
} from "../library/sharedServers";
import {
  kindField,
  locationField,
  locationList,
  matches,
  readerField,
} from "../library/organization";
import { useHarnesses, usePreferences } from "../settings/preferences";
import { all, type Modal, type Open } from "./navigation";
import { edited, type useLibrary } from "./useLibrary";
import type { useNavigation } from "./useNavigation";

// Sorting a thousand collections takes longer than most changes to them.
const sortedGroups = remember(
  (
    groups: string[],
    pinned: string[] | undefined,
    order: string[] | undefined,
    memberships: Snapshot["memberships"],
    sort: CollectionSort,
    used?: Activity,
  ) =>
    sortCollections(
      { catalog: { groups, pinned, order }, memberships },
      sort,
      used,
    ),
);

export function useLibraryWorkspace(
  library: ReturnType<typeof useLibrary>,
  navigation: ReturnType<typeof useNavigation>,
  layout: ReturnType<typeof useHarnesses>,
  activation: Target | undefined,
  setActivation: (target: Target | undefined) => void,
  showSwitch: (target?: Target, reveal?: string) => void,
  recorded: Activity | undefined,
) {
  const { machine, snapshot: source, setProblem, busy, load, change } = library;
  const { changePage, showSettings } = navigation;
  const {
    inspector: preferredInspector,
    collectionSort: [sort],
  } = usePreferences();
  const [narrow, setNarrow] = useState(false);
  const compactInspector = useState(false);
  const [, setOverlay] = compactInspector;
  React.useLayoutEffect(() => {
    // The root's layout width accounts for both window size and UI scale.
    const observer = new ResizeObserver(([entry]) => {
      setNarrow(entry.contentRect.width < 970);
    });
    observer.observe(document.getElementById("root")!);
    return () => observer.disconnect();
  }, []);
  React.useEffect(
    () => setOverlay(false),
    [navigation.page, narrow, setOverlay],
  );
  const [inspector, setInspector] = narrow
    ? compactInspector
    : preferredInspector;
  const used = sort === "used" ? recorded : undefined;
  const snapshot = React.useMemo(() => {
    if (!source) return;
    const shown = libraryView(joinServers(source), layout);
    // Every list of collections follows the order in the sidebar.
    const { groups, pinned, order } = source.catalog;
    const sorted = sortedGroups(
      groups,
      pinned,
      order,
      source.memberships,
      sort,
      used,
    );
    return { ...shown, catalog: { ...shown.catalog, groups: sorted } };
  }, [source, layout, sort, used]);
  const activity = React.useMemo(
    () => source && joinActivity(recorded, source),
    [recorded, source],
  );
  const [view, setView] = useState(all);
  const [query, setQuery] = useState("");
  // The list follows what is typed, which shows without waiting for it.
  const wanted = React.useDeferredValue(query);
  const [kinds, setKinds] = useState<string[]>([]);
  const [focus, setFocus] = useState("");
  const [selected, setSelected] = useState<string[]>([]);
  const [modal, setModal] = useState<Modal>();
  const [value, setValue] = useState("");
  const [editorId, setEditorId] = useState<string>();
  React.useEffect(() => setEditorId(undefined), [machine]);
  React.useEffect(() => {
    if (navigation.page !== "library") setEditorId(undefined);
  }, [navigation.page]);
  function inspect(id: string) {
    setFocus(id);
    setEditorId(id);
  }
  const [lastSort, setLastSort] = useState<{
    catalog: Catalog;
    count: number;
    version: number;
  }>();
  const [locations, setLocations] = useState<string[]>([]);
  const [readers, setReaders] = useState<string[]>([]);

  const index = React.useMemo(
    () => snapshot && libraryIndex(snapshot, activity),
    [snapshot, activity],
  );
  React.useEffect(() => {
    if (readers.some((r) => !layout.enabled(r)))
      setReaders(readers.filter((r) => layout.enabled(r)));
    if (activation && !layout.enabled(activation.harness))
      setActivation(undefined);
    if (selected.length && snapshot) {
      const available = new Set(snapshot.inventory.items.map((r) => r.id));
      setSelected((ids) => ids.filter((id) => available.has(id)));
    }
  }, [layout]);
  if (!snapshot || !source || !index) return null;
  const {
    catalog: c,
    inventory: { items },
    assignments,
    version,
  } = snapshot;
  const host = machine.alias || "This computer";
  const { labels, copies, inView } = index;
  const group = view.startsWith("group:") ? view.slice(6) : "";
  // Copies can have different names. Keep them together.
  const subset =
    view === "Duplicates" ? besideCopies(inView(view), copies) : inView(view);
  // A saved filter's scopes apply until the toolbar chooses others.
  const displayedLocations = locations.length
    ? locations
    : view.startsWith("saved:")
      ? locationList(c.filters[view.slice(6)]?.location)
      : [];
  const filter = {
    query: wanted,
    kind: kindField(kinds),
    reader: readerField(readers),
    location: locationField(displayedLocations),
  };
  const visible = subset.filter((r) =>
    matches(r, labels(r.id), filter, snapshot.home),
  );
  // Suggestions cover the Inbox as shown, or all of it from another view.
  const inboxItems = (
    view === "Inbox"
      ? visible.filter((r) => !selected.length || selected.includes(r.id))
      : inView("Inbox")
  ).filter((r) => r.kind === "Skill" || r.kind === "MCP");
  const item = visible.find((r) => r.id === focus) ?? visible[0];
  function savePaths(edit: (catalog: Catalog) => void, after?: () => void) {
    change(edit, after);
    setSelected([]);
    const { projects } = edited(c, [{ edit }]);
    if (
      locations.some((l) => c.projects.includes(l) && !projects.includes(l))
    ) {
      setLocations([]);
      setReaders([]);
    }
  }
  const update = (
    ids: string[],
    edit: (l: Labels) => void,
    after?: () => void,
  ) =>
    change((d) => {
      for (const id of ids) editLabels(d, id, source.inventory.shared, edit);
    }, after);
  const navigate = (v: string) => {
    setEditorId(undefined);
    changePage("library");
    setView(v);
    setKinds([]);
    setSelected([]);
    setQuery("");
    setFocus("");
    setReaders([]);
    setLocations([]);
  };
  /** Show one resource in the full list, with its details. */
  const show = (id: string) => {
    navigate(all);
    setFocus(id);
    setInspector(true);
  };
  const open: Open = (m) => {
    if (m === "settings" || m === "add")
      return showSettings(m === "add" ? "sources" : "appearance");
    setValue("");
    setProblem("");
    setModal(m);
  };
  const close = () => {
    if (!busy) {
      setModal(undefined);
      setProblem("");
      // Another page picked these for one action, so don't keep them chosen.
      if (navigation.page !== "library") setSelected([]);
    }
  };
  const organize = (ids: string[], g: string) =>
    update(
      ids,
      (l) => {
        if (!l.groups.includes(g)) l.groups.push(g);
      },
      () => {
        setSelected([]);
        setModal(undefined);
      },
    );
  function moveCollection(fromPath: string, name: string) {
    if (!c.groups.includes(fromPath)) return;
    if (
      !name ||
      name.split("/").some((part) => !part || part.trim() !== part) ||
      name.startsWith(fromPath + "/")
    ) {
      setProblem("Choose a valid collection name outside its own subtree.");
      return;
    }
    if (c.groups.includes(name)) {
      setProblem("A collection named “" + name + "” already exists.");
      return;
    }
    void load(
      {
        action: "rename",
        version,
        from: fromPath,
        to: name,
      },
      () => {
        if (group && belongs([group], fromPath))
          setView("group:" + name + group.slice(fromPath.length));
        setModal(undefined);
      },
    );
  }
  const putInFolder = (names: string[], folder: string) =>
    load({ action: "move", version, names, folder }, () => {
      const moved = names.find((name) => group && belongs([group], name));
      const at = folder && folder + "/";
      if (moved)
        setView("group:" + at + leafOf(moved) + group.slice(moved.length));
      setModal(undefined);
    });
  const pinCollection = (name: string, on: boolean) =>
    change((d) => {
      const others = (d.pinned ?? []).filter((g) => g !== name);
      d.pinned = on ? [...others, name] : others;
    });
  const orderCollections = (groups: string[]) =>
    change((d) => {
      d.order = groups;
    });
  const groupAssignments = assignments.filter((a) => a.target.group === group);
  const collectionMenu = (g: string): MenuItem[] => {
    const pinned = !!c.pinned?.includes(g);
    const go = (m: Modal) => () => {
      navigate("group:" + g);
      open(m);
      if (m === "rename") setValue(g);
    };
    return [
      {
        label: "Open",
        icon: <FolderOpen />,
        onSelect: () => navigate("group:" + g),
      },
      {
        label: pinned ? "Unpin" : "Pin to top",
        icon: pinned ? <PinOff /> : <Pin />,
        onSelect: () => pinCollection(g, !pinned),
      },
      "separator",
      {
        label: "Change collection icon…",
        icon: <Palette />,
        onSelect: go("collectionIcon"),
      },
      { label: "Rename…", icon: <Pencil />, onSelect: go("rename") },
      {
        label: "Move to folder…",
        icon: <FolderInput />,
        onSelect: go("move"),
      },
      { label: "Compose…", icon: <Combine />, onSelect: go("composition") },
      { label: "Share…", icon: <Share2 />, onSelect: go("share") },
      {
        label: "Save to a project…",
        icon: <FolderCode />,
        onSelect: go("project"),
      },
      {
        label: "Deploy…",
        icon: <LayoutGrid />,
        onSelect: () =>
          showSwitch(
            assignments.find((a) => a.target.group === g)?.target ?? {
              group: g,
              harness: layout.preferred,
              project: null,
            },
          ),
      },
      "separator",
      {
        label: "Delete…",
        icon: <Trash2 />,
        danger: true,
        onSelect: go("remove"),
      },
    ];
  };
  const ids = selected.length ? selected : item ? [item.id] : [];

  return {
    snapshot,
    source,
    activity,
    narrow,
    editor: {
      item: items.find((r) => r.id === editorId),
      inspect,
      close: () => setEditorId(undefined),
    },
    inspector,
    setInspector,
    lastSort,
    setLastSort,
    host,
    group,
    subset,
    visible,
    inboxItems,
    library,
    index,
    filters: {
      view,
      query,
      setQuery,
      kinds,
      setKinds,
      locations,
      setLocations,
      readers,
      setReaders,
      displayedLocations,
    },
    selection: { item, focus, setFocus, selected, setSelected, ids },
    dialogs: { modal, setModal, value, setValue, open, close },
    actions: {
      save: change,
      savePaths,
      update,
      navigate,
      show,
      organize,
      groupAssignments,
      showSwitch,
      showSettings,
      collectionMenu,
      moveCollection,
      putInFolder,
      pinCollection,
      orderCollections,
    },
  };
}

function besideCopies(items: Resource[], copies: Map<string, Resource[]>) {
  const place = new Map(items.map((r, i) => [r.id, i]));
  const first = new Map(
    items.map((r) => [
      r,
      Math.min(...[r, ...copies.get(r.id)!].map(({ id }) => place.get(id)!)),
    ]),
  );
  return [...items].sort((a, b) => first.get(a)! - first.get(b)!);
}

export type LibraryWorkspace = NonNullable<
  ReturnType<typeof useLibraryWorkspace>
>;
