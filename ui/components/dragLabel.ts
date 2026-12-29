import type { DragEvent } from "react";

const blank = new Image();
blank.src =
  "data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7";

/**
 * Show a copy of `part` at the pointer while something is dragged. The web
 * view on Linux draws its own picture of it twice as big on a HiDPI screen.
 */
export function dragLabel(e: DragEvent, part: Element) {
  // Away from the pointer, because desktops that can't blend windows draw a
  // grey square for a transparent picture.
  e.dataTransfer.setDragImage(blank, 40, 40);
  const label = document.createElement("div");
  label.className =
    "pointer-events-none fixed top-0 left-0 z-50 flex max-w-72 items-center gap-2.5 overflow-hidden rounded-lg border border-line bg-surface px-3 py-1.5 text-sm font-medium text-ink opacity-0 shadow-[0_4px_16px_color-mix(in_srgb,var(--shade)_18%,transparent)] [&_small]:hidden";
  label.ariaHidden = "true";
  label.append(...part.cloneNode(true).childNodes);
  // In a dialog, only what is inside it can be on top.
  (e.currentTarget.closest("dialog") ?? document.body).append(label);
  const follow = ({ clientX, clientY }: MouseEvent) => {
    label.style.translate = `${clientX + 12}px ${clientY + 8}px`;
    label.style.opacity = "1";
  };
  const stop = new AbortController();
  const { signal } = stop;
  const end = () => {
    label.remove();
    stop.abort();
  };
  document.addEventListener("dragover", follow, { capture: true, signal });
  document.addEventListener("dragend", end, { capture: true, signal });
  // The row can be gone before it hears of the end.
  document.addEventListener("drop", end, { capture: true, signal });
}
