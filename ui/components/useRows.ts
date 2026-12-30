import { useCallback, useLayoutEffect, useRef, useState } from "react";
import { flushSync } from "react-dom";
import { layoutRect } from "../lib/uiScale";

/** Rows to draw beyond each edge, so that scrolling doesn't show a gap. */
const beyond = 12;
/** Drawing in steps means that not every bit of scrolling draws the list. */
const step = 8;

function scrollerOf(element: Element) {
  for (let at = element.parentElement; at; at = at.parentElement)
    if (/auto|scroll/.test(getComputedStyle(at).overflowY)) return at;
  return document.documentElement;
}

/**
 * Draws only the rows of a long list that are near the visible part. All rows
 * have the same height, which is `height` until the first ones are measured.
 * `keep` is a row that stays, wherever the list is scrolled. So does the one
 * with the focus.
 */
export function useRows(count: number, height: number, keep = -1) {
  const list = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState(height);
  const [near, setNear] = useState([0, 4 * step, -1]);
  const [first, last, focused] = near;
  useLayoutEffect(() => {
    const element = list.current;
    if (!element) return;
    const scroller = scrollerOf(element);
    let row = size;
    function look() {
      const [a, b] = element!.querySelectorAll(":scope > [data-row]");
      if (b && Number(b.getAttribute("data-row")) === rowOf(a) + 1) {
        const measured = layoutRect(b).top - layoutRect(a).top;
        if (measured > 0) row = measured;
      }
      const above = layoutRect(scroller).top - layoutRect(element!).top;
      const from = Math.floor(above / row / step) * step - beyond;
      const until = Math.ceil((above + scroller.clientHeight) / row / step);
      const active = document.activeElement?.closest("[data-row]");
      const next = [
        Math.max(0, from),
        Math.max(0, until) * step + beyond,
        active?.parentElement === element ? rowOf(active!) : -1,
      ];
      setSize(row);
      setNear((now) => (now.every((n, i) => n === next[i]) ? now : next));
    }
    look();
    const observer = new ResizeObserver(look);
    observer.observe(element);
    observer.observe(scroller);
    // Draw the rows before the browser shows the place where they go.
    const scrolled = () => flushSync(look);
    scroller.addEventListener("scroll", scrolled, { passive: true });
    return () => {
      observer.disconnect();
      scroller.removeEventListener("scroll", scrolled);
    };
  }, [size]);
  /** Scroll a row into view, with `margin` left above and below it. */
  const reveal = useCallback(
    (index: number, margin = 0) => {
      const element = list.current;
      if (!element || index < 0) return;
      const scroller = scrollerOf(element);
      const above = layoutRect(scroller).top - layoutRect(element).top;
      const top = index * size - margin;
      const bottom = (index + 1) * size + margin - scroller.clientHeight;
      if (above > top) scroller.scrollTop += top - above;
      else if (above < bottom) scroller.scrollTop += bottom - above;
    },
    [size],
  );
  const until = Math.min(count, last);
  const from = Math.min(first, Math.max(0, until - 1));
  const others = [...new Set([keep, focused])].filter((row) => row < count);
  const before = others.filter((row) => row >= 0 && row < from);
  const after = others.filter((row) => row >= until);
  const middle = Array.from({ length: until - from }, (_, i) => from + i);
  const shown = [...before, ...middle, ...after];
  return {
    list,
    shown,
    reveal,
    // In place of the rows that aren't drawn.
    space: {
      paddingTop: (from - before.length) * size,
      paddingBottom: (count - until - after.length) * size,
    },
  };
}

const rowOf = (element: Element) => Number(element.getAttribute("data-row"));
