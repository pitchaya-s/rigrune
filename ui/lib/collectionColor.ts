const colors = ["#8463e9", "#26a88a", "#ea9759", "#5e92df", "#d56f9a"];

// Derive the colour from the name so adding or renaming another collection
// does not repaint the rest of the tree.
export const colorOf = (name: string) =>
  colors[
    [...name].reduce((sum, ch) => (sum * 31 + ch.charCodeAt(0)) >>> 0, 7) %
      colors.length
  ];
