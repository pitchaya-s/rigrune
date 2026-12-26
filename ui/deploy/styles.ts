import { cn, outline } from "../components/ui";

// Class lists shared by the Deploy & sync views.

// Each connected machine gets a colour, exposed as --tone.
const tones = [
  "[--tone:#1d6a5d] dark:[--tone:#78cfba]",
  "[--tone:#9a4a14] dark:[--tone:#f3b47c]",
  "[--tone:#2b62c0] dark:[--tone:#8fb6ff]",
  "[--tone:#6745cf] dark:[--tone:#c2afff]",
  "[--tone:#b0366f] dark:[--tone:#f29cc4]",
];
export const tone = (n: number) => tones[n % tones.length];

// A bordered card for a machine or a planned change.
export const card =
  "mt-2.5 rounded-xl border border-line bg-surface px-3.5 py-3";

// The changes chosen so far, at the bottom of the page.
export const stagedBar =
  "sticky -bottom-7 z-5 mt-4 flex flex-wrap items-center gap-x-3 gap-y-2 rounded-xl border border-line bg-surface py-2.5 pr-3 pl-4 shadow-[0_4px_16px_color-mix(in_srgb,var(--shade)_10%,transparent)] dark:shadow-[0_4px_16px_#0006]";

// Machine buttons beside the machine list.
export const connect = cn(outline, "min-h-8 px-2.75 text-sm [&_svg]:size-3.75");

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
  "sticky top-0 z-2 max-w-65 min-w-27.5 px-3.5 py-2.5 text-xs font-medium whitespace-nowrap text-muted",
);
export const firstHeadCell = cn(
  headCell,
  "left-0 z-3 border-r border-r-hairline",
);
export const rowHead = cn(
  cell,
  "sticky left-0 max-w-65 min-w-50 border-r border-hairline px-3.5 py-2.5 font-medium",
);
export const gridRowHead = cn(
  rowHead,
  "z-1 max-w-none min-w-0 py-2 whitespace-nowrap",
);
// The heading of a group of rows. Its text stays in view sideways too.
export const groupHead = cn(
  gridRowHead,
  "static border-r-0 pt-3 pb-1.5 [tbody+tbody_&]:border-t [&>div]:sticky [&>div]:left-3.5 [&>div]:w-max",
);
export const dataCell = cn(cell, "px-1.5 py-2 first-of-type:pl-3 last:pr-3");
export const tableButton =
  "min-h-8 w-full gap-1.25 border border-line bg-transparent px-2 py-0 text-xs whitespace-nowrap text-muted hover:border-purple hover:bg-pale hover:text-purple [&_svg]:size-3.5";
