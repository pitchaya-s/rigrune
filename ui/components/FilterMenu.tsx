import { Check, ChevronDown, type LucideIcon } from "lucide-react";
import {
  useEffect,
  useId,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
} from "react";
import { cn } from "./ui";

type Choice = { value: string; label: string; icon?: ReactNode };
type Props = {
  label: string;
  icon?: LucideIcon;
  value: string;
  options: Choice[];
  disabled?: boolean;
  onChange: (next: string) => void;
};

// Keep focus on the control so Tab leaves the toolbar in its usual order.
export function FilterMenu({
  label,
  icon: Icon,
  value,
  options,
  disabled,
  onChange,
}: Props) {
  const id = useId();
  const active = Math.max(
    0,
    options.findIndex((o) => o.value === value),
  );
  const [cursor, setCursor] = useState<number>();
  const open = cursor !== undefined && !disabled;
  const index = Math.min(cursor ?? active, options.length - 1);
  const root = useRef<HTMLDivElement>(null);
  const typing = useRef({ text: "", time: 0 });
  useEffect(() => {
    if (!open) return;
    function outside(e: PointerEvent) {
      if (!root.current?.contains(e.target as Node)) setCursor(undefined);
    }
    document.addEventListener("pointerdown", outside);
    return () => document.removeEventListener("pointerdown", outside);
  }, [open]);
  useEffect(() => {
    if (open)
      document
        .getElementById(id + "-" + index)
        ?.scrollIntoView({ block: "nearest" });
  }, [open, id, index]);
  function select(i: number) {
    onChange(options[i].value);
    setCursor(undefined);
  }
  function keys(e: KeyboardEvent<HTMLButtonElement>) {
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    switch (e.key) {
      case "Escape":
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
  }
  return (
    <div ref={root} className="relative min-w-0 max-w-[165px]">
      <button
        type="button"
        data-selected={!!value}
        role="combobox"
        aria-label={label}
        aria-haspopup="listbox"
        disabled={disabled}
        aria-expanded={open}
        aria-controls={open ? id : undefined}
        aria-activedescendant={open ? id + "-" + index : undefined}
        onKeyDown={keys}
        onBlur={() => setCursor(undefined)}
        onClick={(e) => {
          e.currentTarget.focus();
          setCursor(open ? undefined : active);
        }}
        className={cn(
          "h-8.75 max-w-full gap-1.75 rounded-lg border border-line bg-surface px-2.5 py-0 text-xs whitespace-nowrap text-ink hover:border-purple aria-expanded:border-purple disabled:cursor-default [&_svg]:w-3.75 [&_svg]:text-muted [&_svg:last-child]:w-3.5",
          // Without an icon the menu sits inside a segmented control.
          !Icon &&
            "h-7.25 max-w-[122px] border-0 bg-transparent px-2 text-muted aria-expanded:bg-surface aria-expanded:text-ink data-[selected=true]:bg-surface data-[selected=true]:text-ink",
        )}
      >
        {options[active].icon ?? (Icon && <Icon />)}
        <span>{options[active].label}</span>
        <ChevronDown />
      </button>
      {open && (
        <div
          role="listbox"
          id={id}
          aria-label={label}
          onMouseDown={(e) => e.preventDefault()}
          className={cn(
            "absolute top-[calc(100%+6px)] right-0 z-10 max-h-[min(275px,37vh)] w-max min-w-[max(100%,172px)] max-w-[min(310px,40vw)] overflow-auto rounded-xl border border-line bg-surface p-1.25 text-sm text-ink shadow-[0_8px_28px_#08082224,0_2px_5px_#08082212]",
            !Icon && "right-auto left-0",
          )}
        >
          {options.map(({ label: caption, value: key, icon }, i) => (
            <div
              key={key}
              role="option"
              aria-selected={i === active}
              id={id + "-" + i}
              data-focused={i === index}
              onClick={() => select(i)}
              onMouseMove={() => setCursor(i)}
              className="flex cursor-pointer items-center gap-2.25 rounded-sm px-2.5 py-2 wrap-anywhere aria-selected:bg-pale aria-selected:font-[570] aria-selected:text-purple aria-[selected=false]:data-[focused=true]:bg-bg"
            >
              {icon}
              <span className="flex-1">{caption}</span>
              {i === active && <Check className="ml-1.25 w-3.75" />}
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
