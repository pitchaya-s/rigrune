import { layoutRect, uiScale } from "../lib/uiScale";
import { Check, ChevronDown, type LucideIcon } from "lucide-react";
import {
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
} from "react";
import { createPortal } from "react-dom";
import { cn, menuPanel } from "./ui";

type Choice = { value: string; label: string; icon?: ReactNode };
type Props = {
  label: string;
  icon?: LucideIcon;
  value: string;
  options: Choice[];
  disabled?: boolean;
  onChange: (next: string) => void;
};

export function SelectField({
  options,
  ...props
}: Omit<Props, "icon" | "options"> & {
  options: (Choice | string)[];
  className?: string;
}) {
  return (
    <FilterMenu
      {...props}
      field
      options={options.map((option) =>
        typeof option === "string" ? { value: option, label: option } : option,
      )}
    />
  );
}

// Keep focus on the control so Tab follows the normal form or toolbar order.
// With `selected`, the menu toggles several values and stays open. Each
// choice reports its value through onChange, and `caption` labels the button.
export function FilterMenu({
  label,
  icon: Icon,
  value,
  options,
  disabled,
  onChange,
  field,
  className,
  selected,
  caption,
  captionIcon,
}: Props & {
  field?: boolean;
  className?: string;
  selected?: string[];
  caption?: ReactNode;
  // The caption brings its own icons, such as harness logos.
  captionIcon?: boolean;
}) {
  const id = useId();
  const multiple = !!selected;
  const active = multiple
    ? 0
    : Math.max(
        0,
        options.findIndex((o) => o.value === value),
      );
  const checked = (i: number) =>
    multiple ? selected.includes(options[i].value) : i === active;
  const [cursor, setCursor] = useState<number>();
  const open = cursor !== undefined && !disabled && options.length > 0;
  const index = Math.min(cursor ?? active, options.length - 1);
  const trigger = useRef<HTMLButtonElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const typing = useRef({ text: "", time: 0 });
  useEffect(() => {
    if (!open) return;
    function close() {
      setCursor(undefined);
    }
    function outside(e: Event) {
      const target = e.target as Node;
      if (!trigger.current?.contains(target) && !list.current?.contains(target))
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
    const button = trigger.current!;
    const menu = list.current!;
    function position(event?: Event) {
      if (event && !(event.target as Node).contains(button)) return;
      const box = layoutRect(button);
      const innerHeight = window.innerHeight / uiScale();
      const innerWidth = window.innerWidth / uiScale();
      if (box.bottom < 0 || box.top > innerHeight) {
        setCursor(undefined);
        return;
      }
      const below = innerHeight - box.bottom - 12;
      const above = box.top - 12;
      menu.style.minWidth =
        Math.min(innerWidth - 12, Math.max(box.width, 172)) + "px";
      const up = below < Math.min(300, menu.scrollHeight + 2) && above > below;
      const left = Icon ? box.right - menu.offsetWidth : box.left;
      menu.style.left =
        Math.max(6, Math.min(left, innerWidth - menu.offsetWidth - 6)) + "px";
      menu.style.maxHeight = Math.min(300, up ? above : below) + "px";
      menu.style.top =
        (up ? box.top - menu.offsetHeight - 6 : box.bottom + 6) + "px";
      menu.style.transformOrigin =
        (up ? "bottom " : "top ") + (Icon ? "right" : "left");
    }
    position();
    document.addEventListener("scroll", position, true);
    return () => document.removeEventListener("scroll", position, true);
  }, [open, Icon, options.length]);
  useLayoutEffect(() => {
    // Scroll only the list. scrollIntoView can move a containing dialog.
    const menu = list.current;
    if (!open || !menu) return;
    const option = menu.children[index] as HTMLElement;
    const top = option.offsetTop;
    const bottom = top + option.offsetHeight;
    if (top < menu.scrollTop) menu.scrollTop = top;
    else if (bottom > menu.scrollTop + menu.clientHeight)
      menu.scrollTop = bottom - menu.clientHeight;
  }, [open, index]);
  function select(i: number) {
    if (multiple) {
      onChange(options[i].value);
      setCursor(i);
      return;
    }
    if (options[i].value !== value) onChange(options[i].value);
    setCursor(undefined);
  }
  function keys(e: KeyboardEvent<HTMLButtonElement>) {
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    switch (e.key) {
      case "Escape":
        if (!open) return;
        setCursor(undefined);
        break;
      case "ArrowDown":
        setCursor(open ? Math.min(options.length - 1, index + 1) : active);
        break;
      case "ArrowUp":
        setCursor(open ? Math.max(0, index - 1) : active);
        break;
      case "Home":
        setCursor(0);
        break;
      case "End":
        setCursor(options.length - 1);
        break;
      case "Enter":
      case " ":
        if (open) select(index);
        else setCursor(active);
        break;
      default: {
        if (e.key.length !== 1) return;
        const now = Date.now();
        const text =
          (now - typing.current.time < 600 ? typing.current.text : "") +
          e.key.toLowerCase();
        typing.current = { time: now, text };
        const match = options.findIndex((o) =>
          o.label.toLowerCase().startsWith(text),
        );
        if (match >= 0) setCursor(match);
      }
    }
    e.preventDefault();
    e.stopPropagation();
  }
  return (
    <>
      <button
        ref={trigger}
        type="button"
        data-selected={multiple ? selected.length > 0 : !!value}
        role="combobox"
        aria-label={label}
        aria-haspopup="listbox"
        disabled={disabled || !options.length}
        aria-expanded={open}
        aria-controls={open ? id : undefined}
        aria-activedescendant={open ? id + "-" + index : undefined}
        onKeyDown={keys}
        onBlur={() => {
          typing.current.text = "";
          setCursor(undefined);
        }}
        onClick={(e) => {
          e.currentTarget.focus();
          setCursor(open ? undefined : active);
        }}
        className={cn(
          "h-8.75 max-w-[165px] gap-1.75 rounded-lg border border-line bg-surface px-2.5 py-0 text-xs whitespace-nowrap text-ink hover:border-purple aria-expanded:border-purple disabled:cursor-default [&_svg]:w-3.75 [&_svg]:text-muted [&_svg:last-child]:w-3.5",
          // Without an icon the menu sits inside a segmented control.
          !field &&
            !Icon &&
            "h-7.25 max-w-[122px] shrink-0 border-0 bg-transparent px-2 text-muted aria-expanded:bg-surface aria-expanded:text-ink data-[selected=true]:bg-surface data-[selected=true]:text-ink",
          field &&
            "h-9 w-full max-w-full justify-start gap-2 text-sm font-normal hover:bg-surface",
          className,
        )}
      >
        {(!multiple && options[active]?.icon) ||
          (Icon && !(multiple && captionIcon) && <Icon />)}
        <span className={field ? "min-w-0 flex-1 text-left" : undefined}>
          {multiple ? caption : (options[active]?.label ?? "No options")}
        </span>
        <ChevronDown />
      </button>
      {open &&
        createPortal(
          <div
            ref={list}
            role="listbox"
            id={id}
            aria-label={label}
            aria-multiselectable={multiple || undefined}
            onMouseDown={(e) => e.preventDefault()}
            className={cn(
              menuPanel,
              "top-0 left-0 max-h-75 w-max max-w-[min(480px,calc(100vw/var(--ui-scale))-12px)] overflow-auto overscroll-contain",
            )}
          >
            {options.map(({ label: caption, value: key, icon }, i) => (
              <div
                key={key}
                role="option"
                aria-selected={checked(i)}
                id={id + "-" + i}
                data-focused={i === index}
                onClick={() => select(i)}
                onMouseMove={() => setCursor(i)}
                className="flex cursor-pointer items-center gap-2.25 rounded-sm px-2.5 py-2 wrap-anywhere aria-selected:bg-pale aria-selected:font-medium aria-selected:text-purple aria-[selected=false]:data-[focused=true]:bg-bg"
              >
                {icon}
                <span className="flex-1">{caption}</span>
                {checked(i) && <Check className="ml-1.25 w-3.75" />}
              </div>
            ))}
          </div>,
          // Modal dialogs keep everything outside their subtree inert.
          trigger.current?.closest("dialog") ?? document.body,
        )}
    </>
  );
}
