import { twMerge } from "tailwind-merge";

// Class lists shared by many components. Pass extra classes through `cn` so a
// later class replaces an earlier one that sets the same property.
export const cn = twMerge;

// Buttons. Plain <button> elements get their base look from app.css.
const action = "min-h-9 px-3.25 py-0 whitespace-nowrap font-medium";
export const primary = cn(
  action,
  "text-white bg-accent hover:bg-accent-hover disabled:hover:bg-accent",
);
export const outline = cn(
  action,
  "rounded-lg border border-line bg-surface hover:border-[color-mix(in_srgb,var(--line),var(--muted)_35%)] hover:bg-bg disabled:hover:bg-transparent",
);
export const dangerous = cn(
  primary,
  "bg-danger-fill hover:bg-danger-hover disabled:hover:bg-danger-fill",
);
export const danger = "hover:text-danger!";

// A row of controls with space between its ends.
export const line = "flex items-center justify-between gap-2.25";

// Segmented control: a tray of buttons where the pressed one is raised.
export const seg = "flex items-center gap-0.5 rounded-lg bg-bg p-0.75";
export const segButton =
  "h-7.25 px-3 py-0 text-xs text-muted hover:bg-[color-mix(in_srgb,var(--surface)_30%,transparent)] hover:text-ink aria-pressed:bg-surface aria-pressed:text-ink aria-pressed:shadow-[0_1px_3px_color-mix(in_srgb,var(--shade)_13%,transparent)]";

// Small sentence-case heading, as used by <h3> and table heads.
export const eyebrow = "text-xs font-medium text-muted";

// Floating menus.
export const menuPanel =
  "fixed z-50 max-w-80 rounded-xl border border-line bg-surface p-1.25 text-sm text-ink shadow-[0_10px_30px_#08082229,0_2px_6px_#08082214] origin-top-left animate-menu-in motion-full:animate-menu-grow";
/** One that lists the choices of a field, and a choice in it. */
export const menuList = cn(
  menuPanel,
  "top-0 left-0 max-h-75 w-max max-w-[min(480px,calc(100vw/var(--ui-scale))-12px)] overflow-auto overscroll-contain",
);
export const menuOption =
  "flex cursor-pointer items-center gap-2.25 rounded-sm px-2.5 py-2 wrap-anywhere aria-selected:bg-pale aria-selected:font-medium aria-selected:text-purple aria-[selected=false]:data-[focused=true]:bg-bg";
export const menuHeading = "px-2.5 pt-1.5 pb-1 text-xs font-medium text-muted";
export const menuRule = "-mx-1.25 my-1.25 border-0 border-t border-line";

// A warning message.
export const alert = "rounded-lg bg-warn-bg px-3.25 py-2.5 text-warn";

// Form field label inside pages and dialogs.
export const field = "my-3 block font-medium";

// Defaults for fields and text inside a page or dialog. `:where` keeps them
// weaker than any class set on the element itself.
const fields =
  "[:where(&)_label]:my-3 [:where(&)_label]:block [:where(&)_label]:font-medium";
export const pageScope = cn(
  fields,
  "[:where(&)_fieldset]:m-0 [:where(&)_fieldset]:min-w-0 [:where(&)_p]:leading-[1.55]",
);
export const dialogScope = cn(fields, "[:where(&)_h3]:mt-5");

// The sidebar, its rows, and the pages beside it share their gutters.
export const sidebar = "sidebar flex h-full flex-col";
export const sidebarItem =
  "my-px w-full justify-start gap-2.5 px-3 py-1.5 font-normal hover:text-ink aria-[current]:bg-selected aria-[current]:font-medium aria-[current]:text-ink aria-[current]:[&_svg]:text-purple short:py-1 [&_svg]:size-4";
export const gutter = "px-6.5 max-[1150px]:px-4";
export const workspacePage = cn(
  pageScope,
  gutter,
  "min-w-0 scroll-pt-(--head) overflow-auto pt-0 pb-10 [scrollbar-gutter:stable]",
);
/** A page that keeps its header and search in place above its own list. */
export const listPage =
  "col-[2/-1] row-[1/-1] flex min-w-0 flex-col overflow-hidden";

// The header of a page: its name on the left, what you can do on the right.
export const pageHeader =
  "@container/head flex h-15 shrink-0 items-center gap-2";
/** The text of a header button, which only keeps its icon where space is short. */
export const headerText = "@max-[500px]/head:hidden";
export const headerButton = "shrink-0 text-muted hover:text-ink";
export const title = "font-display font-semibold tracking-normal";
/** Below the header: a search field, then filters. */
export const toolbar =
  "flex shrink-0 flex-wrap items-center gap-x-1 gap-y-2 pb-3";

// A status chip, coloured by what happened.
const stateTones: Record<string, string> = {
  "in-sync": "bg-mint text-green",
  applied: "bg-mint text-green",
  different: "bg-warn-bg text-warn",
  conflict: "bg-warn-bg text-warn",
  interrupted: "bg-warn-bg text-warn",
  failed: "bg-warn-bg text-warn",
  "left-changed": "bg-pale text-purple",
  "right-changed": "bg-pale text-purple",
  "left-only": "bg-pale text-purple",
  "right-only": "bg-pale text-purple",
  restored: "bg-pale text-purple",
};
export const state = (kind: string) =>
  cn(
    "inline-flex h-5.5 items-center rounded-sm bg-bg px-2 text-xs font-medium whitespace-nowrap text-muted",
    stateTones[kind],
  );

// A plain note, and the quiet line shown when there is nothing to list.
export const change = "rounded-lg bg-bg px-3.25 py-2.5";
export const placeholder = "rounded-none bg-transparent px-0 py-3 text-muted";

// A centred message shown in place of an empty list.
export const empty =
  "mx-auto my-[10%] flex max-w-[370px] flex-col items-center p-5.5 text-center text-sm leading-[1.6] wrap-anywhere text-muted [&_h2]:text-md [&_h2]:text-ink [&>svg]:mb-3 [&>svg]:size-6 [&>svg]:text-muted";

// A full-width row button in a list.
export const option =
  "w-full justify-start rounded-none border-b border-line p-2.75 wrap-anywhere";

// A search or tag box: the frame takes the focus ring, the input stays bare.
export const inputBox =
  "flex min-h-9 items-center gap-2.25 rounded-lg border border-line bg-bg px-2.75 text-muted focus-within:border-focus focus-within:bg-surface focus-within:shadow-[0_0_0_3px_color-mix(in_srgb,var(--focus)_24%,transparent)]";
export const bareInput =
  "min-h-0 border-0 bg-transparent px-0 py-1.75 text-ink focus-visible:outline-none";

// Small rounded buttons for collections and tags.
export const chips = "flex flex-wrap items-center gap-1.25";
export const chip =
  "rounded-sm border-0 bg-bg px-1.75 py-1 text-xs font-normal wrap-anywhere text-ink hover:bg-[color-mix(in_srgb,var(--bg),var(--muted)_14%)] [&_svg]:size-3.25";

// A scrolling list of checkbox rows.
export const members = "max-h-47.5 overflow-auto text-sm text-muted";
export const member =
  "m-0 flex cursor-pointer items-center gap-2.25 rounded-sm px-2.75 py-1.75 text-sm leading-normal font-medium text-ink hover:bg-bg [&_input]:m-0 [&_input]:flex-none [&_input]:align-middle [&_small]:ml-auto [&_small]:whitespace-nowrap";
// The heading of a collapsible member list. It stays in view while the list
// scrolls.
export const memberSummary =
  "sticky top-0 z-1 bg-surface py-1.5 font-medium text-ink";

// A checkbox that lets RigRune take over entries already at a destination.
export const adopt =
  "my-3 block text-sm leading-normal font-normal text-muted [&_input]:mr-1.75 [&_input]:align-middle";

// "Back" links above a sub-view.
export const goBack = "mt-0 mr-0 mb-2 -ml-2 text-muted hover:text-ink";
