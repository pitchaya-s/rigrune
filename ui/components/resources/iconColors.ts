import type { Resource } from "../../lib/types";

export type Kind = Resource["kind"];
export const typeNames = {
  Skill: "Skills",
  MCP: "MCP servers",
  Agent: "Agents",
  Instructions: "Instructions",
  Command: "Commands",
  Rule: "Rules",
  Settings: "Settings",
  Hooks: "Hooks",
  Plugins: "Plugins",
} satisfies Record<Kind, string>;
export const typeStyles = {
  Skill: "bg-skill-bg text-skill",
  MCP: "bg-mint text-green",
  Agent: "bg-[#e1edff] text-[#2e60b3] dark:bg-[#1f3050] dark:text-[#9cc0ff]",
  Instructions: "bg-file-bg text-file",
  Command: "bg-[#e7ecf3] text-[#475772] dark:bg-[#303645] dark:text-[#c3cfe3]",
  Rule: "bg-[#fae4f2] text-[#a62f72] dark:bg-[#45223a] dark:text-[#f3a2d3]",
  Settings: "bg-[#e5f2fd] text-[#126788] dark:bg-[#17384a] dark:text-[#91d9fc]",
  Hooks: "bg-[#ffead5] text-[#984b15] dark:bg-[#42301f] dark:text-[#f5b47e]",
  Plugins: "bg-[#e6f2da] text-[#467123] dark:bg-[#273921] dark:text-[#b6dc8d]",
} satisfies Record<Kind, string>;
export type IconColors = Partial<Record<Kind, string>>;
export function isIconColor(value: unknown): value is string {
  return typeof value === "string" && /^#[0-9a-f]{6}$/i.test(value);
}
export function isIconColors(value: unknown): value is IconColors {
  return (
    !!value &&
    typeof value === "object" &&
    !Array.isArray(value) &&
    Object.entries(value).every(
      ([key, color]) => Object.hasOwn(typeNames, key) && isIconColor(color),
    )
  );
}

export const palette = {
  Violet: "#7750cf",
  Blue: "#2864bf",
  Teal: "#087971",
  Green: "#298044",
  Amber: "#aa640d",
  Red: "#c13e39",
  Pink: "#b43579",
  Slate: "#596579",
};
