import {
  createContext,
  useContext,
  useRef,
  useLayoutEffect,
  useState,
  type ReactNode,
} from "react";
import {
  PanelLeftClose,
  PanelLeftOpen,
  PanelRightClose,
  PanelRightOpen,
} from "lucide-react";
import { useStored } from "../lib/stored";
import { cn, gutter, headerButton, pageHeader, title as titleFont } from "./ui";

export const NavigationPanel = createContext<{
  hidden: boolean;
  toggle: () => void;
} | null>(null);

export function NavigationButton({ inside = false }: { inside?: boolean }) {
  const panel = useContext(NavigationPanel);
  if (!panel || inside === panel.hidden) return null;
  const label = panel.hidden ? "Show sidebar" : "Hide sidebar";
  return (
    <button
      title={label}
      aria-label={label}
      aria-expanded={!panel.hidden}
      className={cn(headerButton, !inside && "-ml-2")}
      onClick={panel.toggle}
    >
      {inside ? <PanelLeftClose /> : <PanelLeftOpen />}
    </button>
  );
}

export function DetailsButton({
  open = false,
  disabled,
  onClick,
}: {
  open?: boolean;
  disabled?: boolean;
  onClick: () => void;
}) {
  return (
    <button
      className={headerButton}
      title={open ? "Hide details" : "Show details"}
      aria-label="Details panel"
      aria-pressed={open}
      disabled={disabled}
      onClick={onClick}
    >
      {open ? <PanelRightClose /> : <PanelRightOpen />}
    </button>
  );
}

/** A message for the open page, shown below its header. */
export const PageNotice = createContext<ReactNode>(null);

/** The header that every page has: its name, then what you can do there. */
export function PageHeader({
  title,
  icon,
  beside,
  below,
  scrolls,
  children,
}: {
  title: ReactNode;
  icon?: ReactNode;
  /** Shown after the name, such as a path or a count. */
  beside?: ReactNode;
  /** Search, filters and messages, which stay in view with the name. */
  below?: ReactNode;
  /** The whole page scrolls, and the header stays in view. */
  scrolls?: boolean;
  /** Buttons at the right edge. */
  children?: ReactNode;
}) {
  const notice = useContext(PageNotice);
  const own = useRef<HTMLDivElement>(null);
  // What sticks inside the page does so below this.
  useLayoutEffect(() => {
    const el = own.current;
    const page = el?.closest("main");
    if (!scrolls || !el || !page) return;
    const measure = () => {
      const height = el.offsetHeight;
      if (height) page.style.setProperty("--head", height + "px");
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    return () => observer.disconnect();
  }, [scrolls]);
  return (
    <div
      ref={own}
      className={cn(
        "shrink-0",
        scrolls
          ? "page-header sticky top-0 z-10 -mx-6.5 mb-3 bg-surface px-6.5 max-[1150px]:-mx-4 max-[1150px]:px-4"
          : gutter,
      )}
    >
      <header className={pageHeader}>
        <NavigationButton />
        {icon}
        <h1 className={cn(titleFont, "flex min-w-0 items-baseline text-xl")}>
          {typeof title === "string" ? (
            <span className="truncate" title={title}>
              {title}
            </span>
          ) : (
            title
          )}
        </h1>
        {beside}
        <div className="ml-auto flex shrink-0 items-center gap-2 pl-3">
          {children}
        </div>
      </header>
      {below}
      {notice}
    </div>
  );
}

const panels = {
  navigation: ["sidebar", 188, 360],
  details: ["details", 242, 540],
  editor: ["file editor", 340, 840],
  mcp: ["MCP details", 240, 840],
  note: ["note", 340, 840],
  session: ["session", 340, 960],
} as const;

export function ResizablePanel({
  name,
  className,
  children,
}: {
  name: keyof typeof panels;
  className: string;
  children: ReactNode;
}) {
  const [label, min, max] = panels[name];
  const left = name === "navigation";
  const [saved, save, reset] = useStored<number | null>(
    "panel:" + name,
    null,
    (n): n is number | null =>
      n === null || (typeof n === "number" && n >= min && n <= max),
  );
  const panelRef = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState<number>(min);
  useLayoutEffect(() => {
    const panel = panelRef.current!;
    const measure = () => setWidth(panel.offsetWidth);
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(panel);
    return () => observer.disconnect();
  }, []);
  const [preview, setPreview] = useState<number>();
  const drag = useRef<{ x: number; width: number; scale: number } | null>(null);
  const clamp = (n: number) => Math.max(min, Math.min(max, Math.round(n)));
  const direction = left ? 1 : -1;
  return (
    <div
      className={cn("relative min-h-0 shrink-0", className)}
      ref={panelRef}
      style={{ width: preview ?? saved ?? undefined }}
    >
      {children}
      <div
        role="separator"
        aria-label={"Resize " + label}
        aria-orientation="vertical"
        aria-valuemin={Math.min(width, min)}
        aria-valuemax={max}
        aria-valuenow={width}
        aria-valuetext={width + " pixels"}
        title="Drag or use arrow keys to resize. Double-click to reset."
        tabIndex={0}
        className={cn(
          "absolute inset-y-0 z-20 flex w-2 cursor-col-resize touch-none items-center justify-center select-none after:h-9 after:w-0.75 after:rounded-full after:bg-line hover:after:bg-accent focus-visible:after:bg-accent active:after:bg-accent",
          left ? "-right-1" : "-left-1",
        )}
        onDoubleClick={reset}
        onKeyDown={(e) => {
          if (e.key === "Home") reset();
          else if (e.key === "ArrowLeft" || e.key === "ArrowRight")
            save(clamp(width + direction * (e.key === "ArrowLeft" ? -16 : 16)));
          else return;
          e.preventDefault();
        }}
        onPointerDown={(e) => {
          if (!e.isPrimary || e.button !== 0) return;
          const panel = panelRef.current!;
          drag.current = {
            x: e.clientX,
            width: panel.offsetWidth,
            scale: panel.getBoundingClientRect().width / panel.offsetWidth,
          };
          e.currentTarget.setPointerCapture(e.pointerId);
        }}
        onPointerMove={(e) => {
          const start = drag.current;
          if (start)
            setPreview(
              clamp(
                start.width + (direction * (e.clientX - start.x)) / start.scale,
              ),
            );
        }}
        onPointerUp={() => {
          if (drag.current && preview !== undefined)
            save(clamp(panelRef.current!.offsetWidth));
        }}
        onLostPointerCapture={() => {
          drag.current = null;
          setPreview(undefined);
        }}
      />
    </div>
  );
}
