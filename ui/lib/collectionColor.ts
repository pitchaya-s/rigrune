import { leafOf } from "./collections";

const colors = ["#8463e9", "#26a88a", "#ea9759", "#5e92df", "#d56f9a"];

// Derive the colour from the name so adding or renaming another collection
// does not repaint the rest of the tree. The folder it is in doesn't count, so
// moving it keeps its colour.
export const colorOf = (name: string) =>
  colors[
    [...leafOf(name)].reduce(
      (sum, ch) => (sum * 31 + ch.charCodeAt(0)) >>> 0,
      7,
    ) % colors.length
  ];
