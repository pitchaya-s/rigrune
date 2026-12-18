import { useLayoutEffect } from "react";
import { useStored } from "./stored";

// How much the interface moves. System uses Full unless the desktop asks for
// less animation, then Off. The level is shown as data-motion on the root
// element, which the stylesheet and the `motion-full:` variant read.
export const motionLevels = ["system", "off", "subtle", "full"] as const;
export type Motion = (typeof motionLevels)[number];
const isMotion = (value: unknown): value is Motion =>
  motionLevels.includes(value as Motion);
const reduce = matchMedia("(prefers-reduced-motion: reduce)");

function show(level: Motion) {
  document.documentElement.dataset.motion =
    level === "system" ? (reduce.matches ? "off" : "full") : level;
}

export function useMotion() {
  const preference = useStored<Motion>("motion", "system", isMotion);
  const [level] = preference;
  useLayoutEffect(() => {
    show(level);
    if (level !== "system") return;
    const follow = () => show(level);
    reduce.addEventListener("change", follow);
    return () => reduce.removeEventListener("change", follow);
  }, [level]);
  return preference;
}
