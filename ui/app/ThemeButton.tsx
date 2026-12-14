import { Moon, Sun, SunMoon } from "lucide-react";
import { themes, type Theme } from "../lib/theme";

const names = { system: "System", light: "Light", dark: "Dark" };
const icons = { system: SunMoon, light: Sun, dark: Moon };

// Each click moves to the next scheme: system, light, dark.
export function ThemeButton({
  theme,
  setTheme,
  className,
}: {
  theme: Theme;
  setTheme: (theme: Theme) => void;
  className?: string;
}) {
  const next = themes[(themes.indexOf(theme) + 1) % themes.length];
  const Icon = icons[theme];
  return (
    <button
      className={className}
      title={"Theme: " + names[theme] + " · click for " + names[next]}
      aria-label={"Theme: " + names[theme]}
      onClick={() => setTheme(next)}
    >
      <Icon />
    </button>
  );
}
