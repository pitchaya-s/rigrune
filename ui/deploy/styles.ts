import { cn, outline } from "../components/ui";

// Class lists shared by the Deploy & sync views.

// Each connected machine gets a colour, exposed as --tone.
const tones = [
  "[--tone:#6745cf] dark:[--tone:#c2afff]",
  "[--tone:#08736d] dark:[--tone:#66dcca]",
  "[--tone:#9a4a14] dark:[--tone:#f3b47c]",
  "[--tone:#2b62c0] dark:[--tone:#8fb6ff]",
  "[--tone:#b0366f] dark:[--tone:#f29cc4]",
];
export const tone = (n: number) => tones[n % tones.length];

// A bordered card for a machine or a planned change.
export const card =
  "mt-2.5 rounded-xl border border-line bg-surface px-3.5 py-3";

// Machine buttons beside the machine list.
export const connect = cn(outline, "min-h-8 px-2.75 text-sm [&_svg]:size-3.75");
export const addMachine = "ml-auto text-purple [&_svg]:size-3.75";

// Introductory text under a heading.
export const lead = "mt-0 mb-4 max-w-[760px]";

// A row of buttons that wraps on narrow windows.
export const buttons = "flex flex-wrap items-center justify-between gap-2.25";

// Tables. The first column and the header stay in view while the table
// scrolls. The last row in each group has no bottom border.
export const matrix = "[&_tbody_tr:last-child>*]:border-b-0";
const cell = "border-b border-line bg-surface text-left";
export const headCell = cn(
  cell,
  "sticky top-0 z-2 max-w-65 min-w-27.5 border-r bg-bg px-3.5 py-2.5 text-xs font-[570] whitespace-nowrap text-muted",
);
export const firstHeadCell = cn(headCell, "left-0 z-3");
export const rowHead = cn(
  cell,
  "sticky left-0 max-w-65 min-w-50 border-r px-3.5 py-2.5 font-semibold",
);
export const dataCell = cn(cell, "px-1.5 py-2 first-of-type:pl-3 last:pr-3");
export const tableButton =
  "min-h-8 w-full gap-1.25 border border-line bg-transparent px-2 py-0 text-xs whitespace-nowrap text-muted hover:border-purple hover:bg-pale hover:text-purple [&_svg]:size-3.5";
