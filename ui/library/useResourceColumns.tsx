import { useTableColumns } from "../components/useTableColumns";

// Icons are 16px wide with 6px between them. Allow another 6px before +N.
const iconWidth = (n: number) => n * 22 - 6;
const countWidth = (n: number) => 8 + String(n).length * 8;

function fitReaders(width: number, count: number) {
  if (iconWidth(count) <= width) return count;
  let shown = Math.floor(width / 22);
  while (shown && shown * 22 + countWidth(count - shown) > width) shown--;
  return shown;
}

// The last column needs a fixed width, and only fits a wide enough table.
const usedWidth = 84;
const usedFits = 640;

export function useResourceColumns(maxReaders: number, showUse: boolean) {
  const {
    width: tableWidth,
    widths: [resource, readers],
    remaining,
    ...columns
  } = useTableColumns(
    "library:column-widths",
    [145, 100, 112],
    (width, gap) => {
      // Exclude the checkbox, star and the four grid gaps.
      const used = showUse && width >= usedFits ? usedWidth + gap : 0;
      const space = width - 18 - 28 - 4 * gap - used;
      return {
        space,
        defaults: [
          Math.min(280, Math.round(space * 0.37)),
          Math.min(
            iconWidth(maxReaders) + 4,
            6 * 22 + countWidth(maxReaders - 6),
            Math.round(space * 0.26),
          ),
        ],
      };
    },
  );
  const usedShown = showUse && tableWidth >= usedFits;
  return {
    ...columns,
    usedShown,
    grid: {
      gridTemplateColumns: `18px ${resource}px ${readers}px minmax(112px,1fr) ${usedShown ? usedWidth + "px " : ""}28px`,
    },
    readerLimit: (count: number) => fitReaders(readers, count),
    collectionWidth: remaining,
  };
}
