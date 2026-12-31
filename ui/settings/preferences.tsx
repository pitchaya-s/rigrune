import {
  isIconColors,
  type IconColors,
} from "../components/resources/iconColors";
import {
  createContext,
  useContext,
  useLayoutEffect,
  useMemo,
  type ReactNode,
} from "react";
import { useView } from "../components/ViewToggle";
import { harnessLayout } from "../lib/harnesses";
import { levels } from "../deploy/suggestions";
import { collectionSorts, folders } from "../lib/collections";
import { toggle, type Snapshot } from "../lib/types";
import { isStrings, useStored } from "../lib/stored";
import { useMotion } from "../lib/motion";
import { useTheme } from "../lib/theme";
import type { Source } from "../discover/sources";

export const accents = ["Teal", "Violet", "Blue", "Rose"] as const;
export const uiSizes = [80, 90, 100, 110, 125, 150] as const;
export const fontSizes = [12, 14, 16, 18] as const;
export const sorts = [
  { value: "", label: "Recommended" },
  { value: "installs", label: "Most installs" },
  { value: "name", label: "Name A–Z" },
  { value: "publisher", label: "Publisher A–Z" },
];

function oneOf<T>(choices: readonly T[]) {
  return (v: unknown): v is T => choices.includes(v as T);
}

function useFlag(key: string, initial: boolean) {
  return useStored(key, initial, (v): v is boolean => typeof v === "boolean");
}

type Folded = { all: boolean; except: string[] };
const isFolded = (v: unknown): v is Folded =>
  typeof v === "object" &&
  v !== null &&
  "all" in v &&
  typeof v.all === "boolean" &&
  "except" in v &&
  isStrings(v.except);

// Keep the original storage keys so toolbar choices survive upgrades.
// Each control shares its state with the corresponding page, even when hidden.
function useDevicePreferences() {
  const theme = useTheme();
  const uiScale = useStored("uiScale", 100, oneOf(uiSizes));
  const [percent] = uiScale;
  useLayoutEffect(() => {
    document.documentElement.style.setProperty(
      "--ui-scale",
      String(percent / 100),
    );
  }, [percent]);
  const iconColors = useStored<IconColors>(
    "resource:icon-colors-by-type",
    {},
    isIconColors,
  );
  const accent = useStored("accent", "Teal", oneOf(accents));
  const motion = useMotion();
  const inspector = useFlag("library:details", true);
  const counts = useFlag("sidebar:counts", true);
  const collectionSort = useStored(
    "sidebar:sort",
    "name",
    oneOf(collectionSorts.map((s) => s.value)),
  );
  const suggestionLevel = useStored(
    "deploy:suggestions",
    "normal",
    oneOf(levels.map((l) => l.value)),
  );
  // Missing until someone opens or closes a folder.
  const closedFolders = useStored<string[] | null>(
    "sidebar:closed-folders",
    null,
    (v): v is string[] | null => v === null || isStrings(v),
  );
  const confirmDelete = useFlag("library:confirm-delete", true);
  const compact = useFlag("library:compact", false);
  const wrap = useFlag("editor:wrap", true);
  const showPrivate = useFlag("editor:private", false);
  const updateSuggestions = useFlag("suggestions:update", true);
  const hideSecrets = useFlag("secrets:hide", true);
  const searchSessions = useFlag("sessions:search", true);
  const fontSize = useStored("editor:fontSize", 14, oneOf(fontSizes));
  const discoverView = useView("discover:view", "list");
  const deployView = useView("deploy:view", "list");
  const hiddenHarnesses = useStored("deploy:hidden-harnesses", [], isStrings);
  const hiddenCollections = useStored(
    "deploy:hidden-collections",
    [],
    isStrings,
  );
  const harnessOrder = useStored("harness:order", [], isStrings);
  const grouping = useStored(
    "deploy:group",
    "collection",
    oneOf(["collection", "location"] as const),
  );
  // Which collections hide their locations: all or none, but for a few.
  // Missing until someone opens or closes one.
  const foldedRows = useStored<Folded | null>(
    "deploy:folded",
    null,
    (v): v is Folded | null => v === null || isFolded(v),
  );
  const sort = useStored(
    "discover:sort",
    "",
    oneOf(sorts.map((s) => s.value)),
    "raw",
  );
  const hideOwned = useFlag("discover:hideOwned", false);
  const relatedCount = useStored<number>(
    "discover:relatedCount",
    6,
    (v): v is number =>
      typeof v === "number" && Number.isSafeInteger(v) && v > 0,
  );
  const searchSources = {
    skills: useFlag("discover:skills.sh", true),
    skillsmp: useFlag("discover:skillsmp", true),
    agentskills: useFlag("discover:agentskills", true),
    copilot: useFlag("discover:copilot", true),
    plugins: useFlag("discover:plugins", true),
    aitmpl: useFlag("discover:aitmpl", true),
    claudeskills: useFlag("discover:claudeskills", true),
    mcp: useFlag("discover:mcpRegistry", true),
    github: useFlag("discover:githubMcp", true),
    docker: useFlag("discover:docker", true),
  } satisfies Record<Source, unknown>;
  const accountSwitching = useFlag("accounts:switching", true);
  const [color] = accent;
  useLayoutEffect(() => {
    document.documentElement.dataset.accent = color;
  }, [color]);
  const panelSettings = {
    harnesses: [hiddenHarnesses, harnessOrder],
    appearance: [theme, accent, uiScale, motion],
    interface: [counts, inspector, compact, confirmDelete, iconColors],
    editor: [wrap, fontSize],
    privacy: [hideSecrets, searchSessions, updateSuggestions, showPrivate],
    workspace: [
      discoverView,
      sort,
      hideOwned,
      relatedCount,
      ...Object.values(searchSources),
      grouping,
      accountSwitching,
    ],
  };
  function resetPanel(panel: keyof typeof panelSettings) {
    for (const [, , reset] of panelSettings[panel]) reset();
  }
  return {
    resetPanel,
    iconColors,
    hiddenHarnesses,
    hiddenCollections,
    harnessOrder,
    theme,
    uiScale,
    accent,
    motion,
    inspector,
    counts,
    collectionSort,
    suggestionLevel,
    closedFolders,
    compact,
    confirmDelete,
    wrap,
    fontSize,
    showPrivate,
    hideSecrets,
    searchSessions,
    updateSuggestions,
    discoverView,
    deployView,
    grouping,
    foldedRows,
    sort,
    hideOwned,
    relatedCount,
    searchSources,
    accountSwitching,
  };
}

const Preferences = createContext<ReturnType<
  typeof useDevicePreferences
> | null>(null);

export function PreferencesProvider({ children }: { children: ReactNode }) {
  const preferences = useDevicePreferences();
  return (
    <Preferences.Provider value={preferences}>{children}</Preferences.Provider>
  );
}

export function usePreferences() {
  const preferences = useContext(Preferences);
  if (!preferences) throw Error("Missing PreferencesProvider");
  return preferences;
}

export function useHarnesses(all: Snapshot["harnesses"]) {
  const {
    hiddenHarnesses: [hidden],
    harnessOrder: [order],
  } = usePreferences();
  return useMemo(() => harnessLayout(all, hidden, order), [all, hidden, order]);
}

/** The folders that are closed in the sidebar and on the Deploy page. */
export function useClosedFolders(groups: string[]) {
  const {
    closedFolders: [saved, save],
  } = usePreferences();
  // A long list is easier to take in with its folders closed.
  const closed = saved ?? (groups.length > 40 ? folders(groups) : []);
  return [closed, save] as const;
}

/** The collections that hide their locations on the Deploy page. */
export function useFoldedRows(groups: string[]) {
  const {
    foldedRows: [saved, save],
  } = usePreferences();
  // A few fit in the window with all of their locations.
  const { all, except } = saved ?? { all: groups.length > 10, except: [] };
  return {
    folded: (group: string) => all !== except.includes(group),
    fold: (group: string) => save({ all, except: toggle(except, group) }),
    foldAll: (all: boolean) => save({ all, except: [] }),
  };
}
