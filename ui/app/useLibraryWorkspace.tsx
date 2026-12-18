import {
  Combine,
  FolderOpen,
  Palette,
  Pencil,
  Power,
  Share2,
  Trash2,
} from "lucide-react";
import React, { useState } from "react";
import { type MenuItem } from "../components/ContextMenu";
import { libraryView } from "../lib/harnesses";
import {
  getLabels,
  type Catalog,
  type Labels,
  type Target,
} from "../lib/types";
import { libraryIndex } from "../library/libraryIndex";
import { kindField, matches } from "../library/organization";
import { useHarnesses, usePreferences } from "../settings/preferences";
import { all, type Modal, type Open } from "./navigation";
import type { useLibrary } from "./useLibrary";
import type { useNavigation } from "./useNavigation";

export function useLibraryWorkspace(
  library: ReturnType<typeof useLibrary>,
  navigation: ReturnType<typeof useNavigation>,
  layout: ReturnType<typeof useHarnesses>,
  activation: Target | undefined,
  setActivation: (target: Target | undefined) => void,
  showSwitch: (target?: Target) => void,
) {
  const { machine, snapshot: source, setProblem, busy, load } = library;
  const { changePage, showSettings } = navigation;
  const { inspector: preferredInspector } = usePreferences();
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
  const snapshot = React.useMemo(
    () => source && libraryView(source, layout),
    [source, layout],
  );
  const [view, setView] = useState(all);
  const [query, setQuery] = useState("");
  const [kinds, setKinds] = useState<string[]>([]);
  const [focus, setFocus] = useState("");
  const [selected, setSelected] = useState<string[]>([]);
  const [modal, setModal] = useState<Modal>();
  const [value, setValue] = useState("");
  const [locked, setLocked] = useState(false);
  const [lastSort, setLastSort] = useState<{
    catalog: Catalog;
    count: number;
    version: number;
  }>();
  const [location, setLocation] = useState("");
  const [filter, setFilter] = useState("");

  const index = React.useMemo(
    () => snapshot && libraryIndex(snapshot),
    [snapshot],
  );
  React.useEffect(() => {
    if (filter && !layout.enabled(filter)) setFilter("");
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
  } = snapshot;
  const host = machine.alias || "This computer";
  const { labels, inView } = index;
  const group = view.startsWith("group:") ? view.slice(6) : "";
  const subset = items.filter((r) => inView(r, view));
  const displayedLocation =
    location ||
    (view.startsWith("saved:") && c.filters[view.slice(6)]?.location) ||
    "";
  const visible = subset.filter((r) =>
    matches(r, labels(r.id), {
      query,
      kind: kindField(kinds),
      reader: filter,
      location: displayedLocation,
    }),
  );
  const inboxItems =
    view === "Inbox"
      ? visible.filter(
          (r) =>
            (!selected.length || selected.includes(r.id)) &&
            (r.kind === "Skill" || r.kind === "MCP"),
        )
      : [];
  const item = visible.find((r) => r.id === focus) ?? visible[0];
  const save = (edit: (d: Catalog) => void, after?: () => void) => {
    const catalog = structuredClone(c);
    edit(catalog);
    void load({ action: "save", version: snapshot.version, catalog }, after);
  };
  function savePaths(edit: (catalog: Catalog) => void, after?: () => void) {
    let removedScope = false;
    save(
      (d) => {
        edit(d);
        removedScope =
          c.projects.includes(location) && !d.projects.includes(location);
      },
      () => {
        setSelected([]);
        if (removedScope) {
          setLocation("");
          setFilter("");
        }
        after?.();
      },
    );
  }
  const update = (
    ids: string[],
    edit: (l: Labels) => void,
    after?: () => void,
  ) =>
    save((d) => {
      for (const id of ids) {
        const l = getLabels(d, id);
        edit(l);
        d.labels[id] = l;
      }
    }, after);
  const navigate = (v: string) => {
    changePage("library");
    setView(v);
    setKinds([]);
    setSelected([]);
    setQuery("");
    setFocus("");
    setFilter("");
    setLocation("");
  };
  const open: Open = (m) => {
    if (m === "settings" || m === "add")
      return showSettings(m === "add" ? "sources" : "appearance");
    setValue("");
    setProblem("");
    setModal(m);
  };
  const close = () => {
    if (locked) {
      setProblem("Save or discard the current draft before closing.");
      return;
    }
    if (!busy) {
      setModal(undefined);
      setProblem("");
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
  const groupAssignments = assignments.filter((a) => a.target.group === group);
  const collectionMenu = (g: string): MenuItem[] => {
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
      "separator",
      {
        label: "Folder color…",
        icon: <Palette />,
        onSelect: go("folderColor"),
      },
      { label: "Rename…", icon: <Pencil />, onSelect: go("rename") },
      { label: "Compose…", icon: <Combine />, onSelect: go("composition") },
      { label: "Share…", icon: <Share2 />, onSelect: go("share") },
      {
        label: "Manage activation",
        icon: <Power />,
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
    narrow,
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
      location,
      setLocation,
      filter,
      setFilter,
      displayedLocation,
    },
    selection: { item, setFocus, selected, setSelected, ids },
    dialogs: { modal, setModal, value, setValue, setLocked, open, close },
    actions: {
      save,
      savePaths,
      update,
      navigate,
      organize,
      groupAssignments,
      showSwitch,
      collectionMenu,
    },
  };
}
export type LibraryWorkspace = NonNullable<
  ReturnType<typeof useLibraryWorkspace>
>;
