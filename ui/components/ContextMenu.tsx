import { uiScale } from "../lib/uiScale";
import { Check, Ellipsis } from "lucide-react";
import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type KeyboardEvent,
  type MouseEvent,
  type ReactNode,
} from "react";
import { createPortal } from "react-dom";
import { cn, danger, menuHeading, menuPanel, menuRule } from "./ui";

export type MenuItem =
  | {
      label: string;
      icon?: ReactNode;
      checked?: boolean;
      disabled?: boolean;
      /** Why it is disabled, for example. */
      title?: string;
      danger?: boolean;
      // Checkbox items stay open so several can be toggled in a row.
      keepOpen?: boolean;
      onSelect: () => void;
    }
  | { heading: string; about?: string }
  | "separator";

// `end` aligns the menu's right edge with x, for menus opened from a button.
export type MenuAnchor = { x: number; y: number; end?: boolean };

// Mouse events carry the pointer position. The keyboard context-menu key
// reports 0,0 in most engines, so fall back to the element that has focus.
export function anchorOf(e: MouseEvent): MenuAnchor {
  if (e.clientX || e.clientY) return { x: e.clientX, y: e.clientY };
  const r = (e.target as Element).getBoundingClientRect();
  return { x: r.left + 8, y: r.bottom };
}

type Props = {
  label: string;
  at: MenuAnchor;
  items: MenuItem[];
  onClose: () => void;
};

export function ContextMenu({ label, at, items, onClose }: Props) {
  const root = useRef<HTMLDivElement>(null);
  const opener = useRef(document.activeElement as HTMLElement | null);
  const [position, setPosition] = useState({ left: at.x, top: at.y });
  const close = useRef(onClose);
  close.current = onClose;
  function dismiss(restore: boolean) {
    close.current();
    if (restore) opener.current?.focus?.();
  }
  useLayoutEffect(() => {
    const menu = root.current!;
    const { width, height } = menu.getBoundingClientRect();
    const scale = uiScale();
    setPosition({
      left:
        Math.max(
          4,
          Math.min(at.end ? at.x - width : at.x, innerWidth - width - 4),
        ) / scale,
      top: Math.max(4, Math.min(at.y, innerHeight - height - 4)) / scale,
    });
    menu.querySelector<HTMLElement>("button:not(:disabled)")?.focus();
  }, [at.x, at.y, at.end]);
  useEffect(() => {
    // A menu button toggles its own menu, so a press on it is not "outside".
    const toggle = opener.current?.hasAttribute("aria-haspopup")
      ? opener.current
      : null;
    function outside(e: Event) {
      const target = e.target as Node;
      if (!root.current?.contains(target) && !toggle?.contains(target))
        close.current();
    }
    function leave() {
      close.current();
    }
    document.addEventListener("pointerdown", outside, true);
    document.addEventListener("scroll", outside, true);
    window.addEventListener("resize", leave);
    window.addEventListener("blur", leave);
    return () => {
      document.removeEventListener("pointerdown", outside, true);
      document.removeEventListener("scroll", outside, true);
      window.removeEventListener("resize", leave);
      window.removeEventListener("blur", leave);
    };
  }, []);
  function keys(e: KeyboardEvent<HTMLDivElement>) {
    const buttons = [
      ...root.current!.querySelectorAll<HTMLButtonElement>(
        "button:not(:disabled)",
      ),
    ];
    const at = buttons.indexOf(document.activeElement as HTMLButtonElement);
    const move = (i: number) =>
      buttons[(i + buttons.length) % buttons.length]?.focus();
    switch (e.key) {
      case "ArrowDown":
        move(at + 1);
        break;
      case "ArrowUp":
        move(at < 0 ? -1 : at - 1);
        break;
      case "Home":
        move(0);
        break;
      case "End":
        move(-1);
        break;
      case "Escape":
      case "Tab":
        dismiss(true);
        break;
      default:
        if (e.key.length !== 1 || e.ctrlKey || e.metaKey || e.altKey) return;
        {
          const key = e.key.toLowerCase();
          const next = [...buttons.slice(at + 1), ...buttons.slice(0, at + 1)];
          next
            .find((b) => b.textContent?.trim().toLowerCase().startsWith(key))
            ?.focus();
        }
    }
    e.preventDefault();
    e.stopPropagation();
  }
  return createPortal(
    <div
      ref={root}
      role="menu"
      aria-label={label}
      className={cn(
        menuPanel,
        "max-h-[calc(calc(100vh/var(--ui-scale))-8px)] min-w-50 overflow-auto",
      )}
      style={position}
      onKeyDown={keys}
      onContextMenu={(e) => e.preventDefault()}
    >
      {items.map((item, i) => {
        if (item === "separator")
          return <hr key={i} role="separator" className={menuRule} />;
        if ("heading" in item)
          return (
            <div key={i} role="presentation" className={menuHeading}>
              {item.heading}
              {item.about && (
                <p className="m-0 mt-0.5 max-w-60 leading-normal font-normal">
                  {item.about}
                </p>
              )}
            </div>
          );
        const checkable = item.checked !== undefined;
        return (
          <button
            key={i}
            type="button"
            role={checkable ? "menuitemcheckbox" : "menuitem"}
            aria-checked={checkable ? item.checked : undefined}
            disabled={item.disabled}
            title={item.title}
            className={cn(
              "min-h-7.5 w-full gap-2.25 rounded-sm bg-transparent px-2.5 py-0 whitespace-nowrap transition-none [font:inherit] enabled:hover:bg-bg enabled:focus:bg-bg enabled:focus:outline-none [&>svg]:size-3.75 [&>svg]:text-muted",
              item.danger &&
                cn(danger, "enabled:text-danger [&>svg]:text-inherit"),
            )}
            onClick={() => {
              item.onSelect();
              if (!item.keepOpen) dismiss(true);
            }}
          >
            {checkable ? (
              <span className="inline-grid w-3.75 flex-none place-items-center">
                {item.checked && <Check className="size-3.5 text-accent" />}
              </span>
            ) : null}
            {item.icon}
            <span className="flex-1">{item.label}</span>
          </button>
        );
      })}
    </div>,
    opener.current?.closest("dialog") ?? document.body,
  );
}

/** The "…" button for actions that don't need a button of their own. */
export function MenuButton({
  label,
  menu,
  items,
  end,
  className,
}: {
  label: string;
  menu: string;
  items: MenuItem[];
  end?: boolean;
  className?: string;
}) {
  const [at, setAt] = useState<MenuAnchor>();
  return (
    <>
      <button
        className={cn("shrink-0 text-muted hover:text-ink", className)}
        title={label}
        aria-label={label}
        aria-haspopup="menu"
        aria-expanded={!!at}
        onClick={(e) => {
          const r = e.currentTarget.getBoundingClientRect();
          setAt(
            at
              ? undefined
              : { x: end ? r.right : r.left, y: r.bottom + 4, end },
          );
        }}
      >
        <Ellipsis />
      </button>
      {at && (
        <ContextMenu
          label={menu}
          at={at}
          items={items}
          onClose={() => setAt(undefined)}
        />
      )}
    </>
  );
}
