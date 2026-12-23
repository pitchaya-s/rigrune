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
import { cn, tabs } from "./ui";

export const NavigationPanel = createContext<{
  hidden: boolean;
  toggle: () => void;
} | null>(null);

export function NavigationButton({ inside = false }: { inside?: boolean }) {
  const panel = useContext(NavigationPanel);
  if (!panel || inside === panel.hidden) return null;
  const label = panel.hidden ? "Show navigation" : "Hide navigation";
  return (
    <button
      title={label}
      aria-label={label}
      aria-expanded={!panel.hidden}
      className="shrink-0 text-muted hover:text-ink"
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
      className="shrink-0 text-muted hover:text-ink"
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

/** A message for the open page, shown below its bar. */
export const PageNotice = createContext<ReactNode>(null);

export function WorkspaceBar({
  title,
  children,
}: {
  title: string;
  children: ReactNode;
}) {
  return (
    <>
      <header
        className={cn(
          tabs,
          "sticky top-0 z-10 -mx-7 mb-4 min-h-15 bg-surface px-7 max-[1100px]:-mx-4.5 max-[1100px]:px-4.5",
        )}
      >
        <NavigationButton />
        <h1 className="sr-only">{title}</h1>
        {children}
      </header>
      {useContext(PageNotice)}
    </>
  );
}

const panels = {
  navigation: ["navigation", 188, 360],
  details: ["details", 242, 540],
  editor: ["file editor", 340, 840],
  mcp: ["MCP details", 240, 840],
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
