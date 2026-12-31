import { useEffect, useLayoutEffect, type RefObject } from "react";
import { layoutRect, uiScale } from "../lib/uiScale";

/** Keeps the list of a control next to it, and closes it when someone goes on
 * with something else. `index` is the row to keep in view. */
export function usePopup({
  open,
  close,
  anchor,
  menu: panel,
  index,
  count,
  right = false,
}: {
  open: boolean;
  close: () => void;
  anchor: RefObject<HTMLElement | null>;
  menu: RefObject<HTMLElement | null>;
  index: number;
  /** How many rows there are, which decides how much space it takes. */
  count: number;
  /** Line up the right sides. */
  right?: boolean;
}) {
  useEffect(() => {
    if (!open) return;
    function outside(e: Event) {
      const target = e.target as Node;
      if (!anchor.current?.contains(target) && !panel.current?.contains(target))
        close();
    }
    document.addEventListener("pointerdown", outside, true);
    window.addEventListener("resize", close);
    window.addEventListener("blur", close);
    return () => {
      document.removeEventListener("pointerdown", outside, true);
      window.removeEventListener("resize", close);
      window.removeEventListener("blur", close);
    };
  }, [open]);

  // Escape scrolling panels and open above the field when space is tight.
  useLayoutEffect(() => {
    if (!open) return;
    const button = anchor.current!;
    const menu = panel.current!;
    function position(event?: Event) {
      if (event && !(event.target as Node).contains(button)) return;
      const box = layoutRect(button);
      const innerHeight = window.innerHeight / uiScale();
      const innerWidth = window.innerWidth / uiScale();
      if (box.bottom < 0 || box.top > innerHeight) {
        close();
        return;
      }
      const below = innerHeight - box.bottom - 12;
      const above = box.top - 12;
      menu.style.minWidth =
        Math.min(innerWidth - 12, Math.max(box.width, 172)) + "px";
      const up = below < Math.min(300, menu.scrollHeight + 2) && above > below;
      const left = right ? box.right - menu.offsetWidth : box.left;
      menu.style.left =
        Math.max(6, Math.min(left, innerWidth - menu.offsetWidth - 6)) + "px";
      menu.style.maxHeight = Math.min(300, up ? above : below) + "px";
      menu.style.top =
        (up ? box.top - menu.offsetHeight - 6 : box.bottom + 6) + "px";
      menu.style.transformOrigin =
        (up ? "bottom " : "top ") + (right ? "right" : "left");
    }
    position();
    document.addEventListener("scroll", position, true);
    return () => document.removeEventListener("scroll", position, true);
  }, [open, right, count]);
  useLayoutEffect(() => {
    // Scroll only the list. scrollIntoView can move a containing dialog.
    const menu = panel.current;
    const option = menu?.children[index] as HTMLElement | undefined;
    if (!open || !menu || !option) return;
    const top = option.offsetTop;
    const bottom = top + option.offsetHeight;
    if (top < menu.scrollTop) menu.scrollTop = top;
    else if (bottom > menu.scrollTop + menu.clientHeight)
      menu.scrollTop = bottom - menu.clientHeight;
  }, [open, index]);
}
