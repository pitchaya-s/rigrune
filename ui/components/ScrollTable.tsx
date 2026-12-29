import { layoutRect } from "../lib/uiScale";
import {
  useEffect,
  useLayoutEffect,
  useRef,
  type MouseEventHandler,
  type ReactNode,
  type RefObject,
  type TableHTMLAttributes,
} from "react";
import { cn } from "./ui";

type Props = {
  className?: string;
  head: ReactNode;
  children: ReactNode;
  table?: TableHTMLAttributes<HTMLTableElement>;
  onHeadContextMenu?: MouseEventHandler;
  bodyRef?: RefObject<HTMLDivElement | null>;
};

// A wide table scrolls sideways in its own box but vertically with the page.
// A copy of the header row covers the real one and sticks to the top of the
// page while the table is in view. The real header stays in the table, so
// assistive technology still announces column headers.
export function ScrollTable({
  className,
  head,
  children,
  table,
  onHeadContextMenu,
  bodyRef,
}: Props) {
  const own = useRef<HTMLDivElement>(null);
  const body = bodyRef ?? own;
  const copy = useRef<HTMLDivElement>(null);
  const fit = useRef(() => {});
  fit.current = () => {
    const scroller = body.current;
    const twin = copy.current?.querySelector("table");
    const real = scroller?.querySelector("thead");
    if (!scroller || !twin || !real) return;
    const copies = twin.querySelectorAll("th");
    twin.style.width = layoutRect(real).width + "px";
    real.querySelectorAll("th").forEach((cell, i) => {
      const { width, height } = layoutRect(cell);
      const style = copies[i]?.style;
      if (!style) return;
      style.width = style.minWidth = style.maxWidth = width + "px";
      style.height = height + "px";
    });
    scroller.style.marginTop = -layoutRect(real).height + "px";
    copy.current!.scrollLeft = scroller.scrollLeft;
  };
  useLayoutEffect(() => {
    fit.current();
  });
  useEffect(() => {
    const scroller = body.current!;
    const watch = new ResizeObserver(() => fit.current());
    watch.observe(scroller);
    watch.observe(scroller.querySelector("table")!);
    return () => watch.disconnect();
  }, []);
  const tableClass = cn(
    "min-w-full border-spacing-0 text-sm",
    table?.className,
  );
  return (
    <div className={cn("mt-3.5 rounded-xl border border-line", className)}>
      <div
        className="sticky top-[var(--head,0px)] z-4 overflow-hidden rounded-t-[9px]"
        ref={copy}
        aria-hidden="true"
      >
        <table
          className={cn(tableClass, "table-fixed")}
          onContextMenu={onHeadContextMenu}
        >
          <thead>{head}</thead>
        </table>
      </div>
      <div
        // Relative, so that the labels for screen readers in the far columns stay
        // inside instead of widening the window.
        className="relative overflow-x-auto overflow-y-hidden rounded-[9px] [scrollbar-color:var(--muted)_var(--bg)]"
        ref={body}
        onScroll={(e) => {
          if (copy.current)
            copy.current.scrollLeft = e.currentTarget.scrollLeft;
        }}
      >
        <table {...table} className={tableClass}>
          <thead>{head}</thead>
          {children}
        </table>
      </div>
    </div>
  );
}
