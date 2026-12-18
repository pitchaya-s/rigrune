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
import type { Snapshot } from "../lib/types";
import { isStrings, useStored } from "../lib/stored";
import { useTheme } from "../lib/theme";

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
  const reduceMotion = useFlag("reduceMotion", false);
  const inspector = useFlag("library:details", true);
  const counts = useFlag("sidebar:counts", true);
  const compact = useFlag("library:compact", false);
  const wrap = useFlag("editor:wrap", true);
  const fontSize = useStored("editor:fontSize", 14, oneOf(fontSizes));
  const discoverView = useView("discover:view");
  const deployView = useView("deploy:view");
  const hiddenHarnesses = useStored("deploy:hidden-harnesses", [], isStrings);
  const harnessOrder = useStored("harness:order", [], isStrings);
  const grouping = useStored(
    "deploy:group",
    "collection",
    oneOf(["collection", "location"] as const),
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
  const searchSkills = useFlag("discover:skills.sh", true);
  const searchSkillsMp = useFlag("discover:skillsmp", true);
  const searchAgentSkills = useFlag("discover:agentskills", true);
  const searchTemplates = useFlag("discover:aitmpl", true);
  const searchComponents = useFlag("discover:claudeskills", true);
  const searchMcp = useFlag("discover:mcpRegistry", true);
  const accountSwitching = useFlag("accounts:switching", true);
  const [color] = accent;
  const [reduced] = reduceMotion;
  useLayoutEffect(() => {
    const root = document.documentElement;
    root.dataset.accent = color;
    root.toggleAttribute("data-reduce-motion", reduced);
  }, [color, reduced]);
  const panelSettings = {
    harnesses: [hiddenHarnesses, harnessOrder],
    appearance: [theme, accent, uiScale, reduceMotion],
    interface: [counts, inspector, compact, iconColors],
    editor: [wrap, fontSize],
    workspace: [
      discoverView,
      sort,
      hideOwned,
      relatedCount,
      searchSkills,
      searchSkillsMp,
      searchAgentSkills,
      searchTemplates,
      searchComponents,
      searchMcp,
      deployView,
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
    harnessOrder,
    theme,
    uiScale,
    accent,
    reduceMotion,
    inspector,
    counts,
    compact,
    wrap,
    fontSize,
    discoverView,
    deployView,
    grouping,
    sort,
    hideOwned,
    relatedCount,
    searchSkills,
    searchSkillsMp,
    searchAgentSkills,
    searchTemplates,
    searchComponents,
    searchMcp,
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
