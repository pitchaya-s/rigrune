import { useLayoutEffect } from "react";
import { useStored } from "./stored";

// The colour scheme follows the system unless the user picks light or dark.
// The choice is shown as data-theme on the root element, which the stylesheet
// and Tailwind's `dark:` variant read.
export type Theme = "system" | "light" | "dark";
export const themes: Theme[] = ["system", "light", "dark"];
const isTheme = (value: unknown): value is Theme =>
  themes.includes(value as Theme);
const system = matchMedia("(prefers-color-scheme: dark)");

function show(theme: Theme) {
  const dark = theme === "dark" || (theme === "system" && system.matches);
  document.documentElement.dataset.theme = dark ? "dark" : "light";
}

export function useTheme() {
  const preference = useStored<Theme>("theme", "system", isTheme);
  const [theme] = preference;
  // Before the first paint, so a saved choice never flashes the other scheme.
  useLayoutEffect(() => {
    show(theme);
    if (theme !== "system") return;
    const follow = () => show(theme);
    system.addEventListener("change", follow);
    return () => system.removeEventListener("change", follow);
  }, [theme]);
  return preference;
}

export const isDark = () => document.documentElement.dataset.theme === "dark";
