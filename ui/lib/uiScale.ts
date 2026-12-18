// Client rects and pointer coordinates include CSS zoom. Fixed offsets,
// column widths and scroll dimensions are in unscaled layout pixels.
export function uiScale() {
  return (
    Number(document.documentElement.style.getPropertyValue("--ui-scale")) || 1
  );
}
export function layoutRect(element: Element) {
  const box = element.getBoundingClientRect();
  const scale = uiScale();
  return new DOMRect(
    box.x / scale,
    box.y / scale,
    box.width / scale,
    box.height / scale,
  );
}
