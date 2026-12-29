import { createContext, useContext, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { cn, sidebarItem, title as titleFont } from "./ui";
import { NavigationButton } from "./WorkspacePanels";

/** The sidebar, for the page that is open. Other pages stay mounted without
 * one, and nobody gets it while the sidebar is hidden. */
export const PaneSlot = createContext<HTMLElement | null>(null);

/** What the open page puts in the sidebar: where you can go inside it. */
export function Pane({
  title,
  action,
  above,
  label = title,
  children,
}: {
  title: string;
  /** Buttons beside the title. */
  action?: ReactNode;
  /** What stays in place while the rest scrolls. */
  above?: ReactNode;
  label?: string;
  children: ReactNode;
}) {
  const slot = useContext(PaneSlot);
  if (!slot) return null;
  return createPortal(
    <>
      <header className="flex h-15 shrink-0 items-center gap-0.5 pr-2.5 pl-5">
        <h2 className={cn(titleFont, "min-w-0 flex-1 truncate text-md")}>
          {title}
        </h2>
        {action}
        <NavigationButton inside />
      </header>
      {above}
      <nav
        aria-label={label}
        className="min-h-0 flex-1 overflow-auto px-2 pb-3 [scrollbar-width:thin]"
      >
        {children}
      </nav>
    </>,
    slot,
  );
}

/** One place in the sidebar. */
export function PaneItem({
  icon,
  label,
  name,
  count,
  current,
  title,
  disabled,
  className,
  onClick,
}: {
  icon: ReactNode;
  label: ReactNode;
  /** What the button is called when its label says more than that. */
  name?: string;
  count?: ReactNode;
  current: boolean;
  title?: string;
  disabled?: boolean;
  className?: string;
  onClick: () => void;
}) {
  return (
    <button
      aria-current={current ? "page" : undefined}
      aria-label={name}
      className={cn(sidebarItem, className)}
      title={title}
      disabled={disabled}
      onClick={onClick}
    >
      {icon}
      <span className="min-w-0 flex-1">{label}</span>
      {count !== undefined && count !== null && (
        <small className="shrink-0 tabular-nums">{count}</small>
      )}
    </button>
  );
}

/** Names a group of places in the sidebar. */
export function PaneHeading({
  children,
  action,
}: {
  children: ReactNode;
  action?: ReactNode;
}) {
  return (
    <div className="mt-4 mb-0.5 flex min-h-7 items-center gap-1 pr-1 pl-3 short:mt-2">
      <h3
        className={cn(
          "m-0 min-w-0 flex-1",
          typeof children === "string" && "truncate",
        )}
      >
        {children}
      </h3>
      {action}
    </div>
  );
}
