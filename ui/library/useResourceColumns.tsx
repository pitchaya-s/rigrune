import { countWidth, logosWidth } from "../components/harnesses/HarnessLogo";
import { useTableColumns } from "../components/useTableColumns";

// These columns need a fixed width, and only fit a wide enough table.
const usedWidth = 76;
const usedFits = 600;
const typeWidth = 80;
const typeFits = 620;
const bothFit = 700;

export function useResourceColumns(maxReaders: number, showUse: boolean) {
  const typeFrom = showUse ? bothFit : typeFits;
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
      const type = width >= typeFrom ? typeWidth + gap : 0;
      const space = width - 18 - 28 - 4 * gap - used - type;
      return {
        space,
        defaults: [
          Math.min(320, Math.round(space * 0.42)),
          Math.min(
            logosWidth(maxReaders) + 4,
            6 * 22 + countWidth(maxReaders - 6),
            Math.round(space * 0.26),
          ),
        ],
      };
    },
  );
  const usedShown = showUse && tableWidth >= usedFits;
  const typeShown = tableWidth >= typeFrom;
  return {
    ...columns,
    usedShown,
    typeShown,
    grid: {
      gridTemplateColumns: `18px ${resource}px ${typeShown ? typeWidth + "px " : ""}${readers}px minmax(112px,1fr) ${usedShown ? usedWidth + "px " : ""}28px`,
    },
    readerWidth: readers,
    collectionWidth: remaining,
  };
}
