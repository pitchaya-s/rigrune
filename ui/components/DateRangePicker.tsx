import { CalendarDays, ChevronLeft, ChevronRight } from "lucide-react";
import {
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type KeyboardEvent,
} from "react";
import { createPortal } from "react-dom";
import { layoutRect, uiScale } from "../lib/uiScale";
import { cn, menuPanel } from "./ui";

// Dates are ISO days (YYYY-MM-DD) in UTC.
const dayMs = 86400000;
const shift = (date: string, days: number) =>
  new Date(Date.parse(date) + days * dayMs).toISOString().slice(0, 10);
const monthOf = (date: string) => date.slice(0, 7);
const shiftMonth = (month: string, by: number) => {
  const d = new Date(month + "-01T00:00:00Z");
  d.setUTCMonth(d.getUTCMonth() + by);
  return d.toISOString().slice(0, 7);
};
// The same day in another month, or its last day when shorter.
const sameDay = (date: string, by: number) => {
  const month = shiftMonth(monthOf(date), by);
  const [year, mon] = month.split("-").map(Number);
  const last = new Date(Date.UTC(year, mon, 0)).getUTCDate();
  return (
    month + "-" + String(Math.min(Number(date.slice(8)), last)).padStart(2, "0")
  );
};
const clamp = (date: string, min: string, max: string) =>
  date < min ? min : date > max ? max : date;

function show(date: string, options: Intl.DateTimeFormatOptions) {
  return new Date(date + "T00:00:00Z").toLocaleDateString(undefined, {
    ...options,
    timeZone: "UTC",
  });
}

// Sunday is 0. Follow the locale where the browser reports it.
function firstWeekday() {
  try {
    const locale = new Intl.Locale(navigator.language) as Intl.Locale & {
      getWeekInfo?: () => { firstDay: number };
      weekInfo?: { firstDay: number };
    };
    const info = locale.getWeekInfo?.() ?? locale.weekInfo;
    return info ? info.firstDay % 7 : 0;
  } catch {
    return 0;
  }
}

export function formatRange(from: string, through: string, today: string) {
  const year = today.slice(0, 4);
  const short = (date: string) =>
    show(date, {
      month: "short",
      day: "numeric",
      year: date.slice(0, 4) === year ? undefined : "numeric",
    });
  return from === through ? short(from) : short(from) + " – " + short(through);
}

// A button that shows a range and opens a month calendar. The first click
// picks the start, the second the end. Escape or clicking away keeps the
// previous range.
export function DateRangePicker({
  label,
  from,
  through,
  min,
  max,
  onChange,
}: {
  label: string;
  from: string;
  through: string;
  min: string;
  max: string;
  onChange: (from: string, through: string) => void;
}) {
  const id = useId();
  const [open, setOpen] = useState(false);
  const [month, setMonth] = useState(monthOf(through));
  const [focus, setFocus] = useState(through);
  const [start, setStart] = useState<string>();
  const [hover, setHover] = useState<string>();
  const trigger = useRef<HTMLButtonElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const grid = useRef<HTMLDivElement>(null);
  const weekStart = useState(firstWeekday)[0];

  function openAt(date: string) {
    const day = clamp(date, min, max);
    setFocus(day);
    setMonth(monthOf(day));
    setStart(undefined);
    setHover(undefined);
    setOpen(true);
  }
  function close(refocus = true) {
    setOpen(false);
    setStart(undefined);
    if (refocus) trigger.current?.focus();
  }
  function pick(date: string) {
    if (date < min || date > max) return;
    if (!start) {
      setStart(date);
      setFocus(date);
      return;
    }
    const [a, b] = start <= date ? [start, date] : [date, start];
    onChange(a, b);
    close();
  }
  function move(date: string) {
    const next = clamp(date, min, max);
    setFocus(next);
    setMonth(monthOf(next));
  }

  useEffect(() => {
    if (!open) return;
    function outside(e: Event) {
      const target = e.target as Node;
      if (
        !trigger.current?.contains(target) &&
        !panel.current?.contains(target)
      )
        close(false);
    }
    const resize = () => close(false);
    // Paging to the last month disables the focused button, which drops focus
    // to the page and out of reach of the panel's own keys.
    function escape(e: globalThis.KeyboardEvent) {
      if (e.key !== "Escape" || e.target !== document.body) return;
      e.preventDefault();
      close();
    }
    document.addEventListener("pointerdown", outside, true);
    document.addEventListener("keydown", escape);
    window.addEventListener("resize", resize);
    return () => {
      document.removeEventListener("pointerdown", outside, true);
      document.removeEventListener("keydown", escape);
      window.removeEventListener("resize", resize);
    };
    // close only resets local state.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  useLayoutEffect(() => {
    if (!open) return;
    const button = trigger.current!;
    const menu = panel.current!;
    function position(event?: Event) {
      if (event && !(event.target as Node).contains(button)) return;
      const box = layoutRect(button);
      const innerHeight = window.innerHeight / uiScale();
      const innerWidth = window.innerWidth / uiScale();
      if (box.bottom < 0 || box.top > innerHeight) {
        close(false);
        return;
      }
      const below = innerHeight - box.bottom - 12;
      const up = below < menu.offsetHeight && box.top - 12 > below;
      menu.style.left =
        Math.max(6, Math.min(box.left, innerWidth - menu.offsetWidth - 6)) +
        "px";
      menu.style.top =
        (up ? box.top - menu.offsetHeight - 6 : box.bottom + 6) + "px";
      menu.style.transformOrigin = up ? "bottom left" : "top left";
    }
    position();
    document.addEventListener("scroll", position, true);
    return () => document.removeEventListener("scroll", position, true);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  // Move focus with the keyboard cursor while the calendar is open.
  useEffect(() => {
    if (!open) return;
    grid.current
      ?.querySelector<HTMLButtonElement>(`[data-date="${focus}"]`)
      ?.focus();
  }, [open, focus, month]);

  function keys(e: KeyboardEvent<HTMLDivElement>) {
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    const weekday = (new Date(focus).getUTCDay() - weekStart + 7) % 7;
    const steps: Record<string, () => string> = {
      ArrowLeft: () => shift(focus, -1),
      ArrowRight: () => shift(focus, 1),
      ArrowUp: () => shift(focus, -7),
      ArrowDown: () => shift(focus, 7),
      Home: () => shift(focus, -weekday),
      End: () => shift(focus, 6 - weekday),
      PageUp: () => sameDay(focus, -1),
      PageDown: () => sameDay(focus, 1),
    };
    if (e.key === "Escape") close();
    else if (steps[e.key]) {
      const next = clamp(steps[e.key](), min, max);
      move(next);
      if (start) setHover(next);
    } else return;
    e.preventDefault();
    e.stopPropagation();
  }

  // Six rows keep the panel the same height in every month.
  const first = month + "-01";
  const lead = (new Date(first).getUTCDay() - weekStart + 7) % 7;
  const cells = Array.from({ length: 42 }, (_, i) => shift(first, i - lead));
  const weekdays = cells.slice(0, 7).map((d) => show(d, { weekday: "narrow" }));
  const weekdayNames = cells
    .slice(0, 7)
    .map((d) => show(d, { weekday: "long" }));
  // One day in the shown month takes Tab.
  const enabled = cells.filter(
    (d) => monthOf(d) === month && d >= min && d <= max,
  );
  const tabbable = enabled.includes(focus) ? focus : enabled[0];
  const end = start ? (hover ?? start) : undefined;
  const [lo, hi] = start
    ? start <= end!
      ? [start, end!]
      : [end!, start]
    : [from, through];
  const days = 1 + (Date.parse(hi) - Date.parse(lo)) / dayMs;

  return (
    <>
      <button
        ref={trigger}
        type="button"
        aria-label={label}
        aria-haspopup="dialog"
        aria-expanded={open}
        aria-controls={open ? id : undefined}
        title={label + " (UTC)"}
        onClick={() => (open ? close() : openAt(through))}
        onKeyDown={(e) => {
          if (e.key === "ArrowDown" && !open) {
            e.preventDefault();
            openAt(through);
          }
        }}
        className="h-9 gap-2 rounded-lg border border-line bg-surface px-2.5 py-0 text-sm font-normal whitespace-nowrap text-ink tabular-nums hover:border-purple hover:bg-surface aria-expanded:border-purple [&_svg]:w-3.75 [&_svg]:text-muted"
      >
        <CalendarDays />
        {formatRange(from, through, max)}
      </button>
      {open &&
        createPortal(
          <div
            ref={panel}
            id={id}
            role="dialog"
            data-month={month}
            aria-label={label}
            onKeyDown={keys}
            onMouseLeave={() => setHover(undefined)}
            className={cn(menuPanel, "top-0 left-0 w-[264px] max-w-none p-3")}
          >
            <div className="mb-2 flex items-center justify-between">
              <MonthButton
                label="Previous month"
                disabled={month <= monthOf(min)}
                onClick={() => setMonth(shiftMonth(month, -1))}
              >
                <ChevronLeft />
              </MonthButton>
              <div aria-live="polite" className="text-sm font-semibold">
                {show(first, { month: "long", year: "numeric" })}
              </div>
              <MonthButton
                label="Next month"
                disabled={month >= monthOf(max)}
                onClick={() => setMonth(shiftMonth(month, 1))}
              >
                <ChevronRight />
              </MonthButton>
            </div>
            <div
              ref={grid}
              role="grid"
              aria-label={show(first, { month: "long", year: "numeric" })}
            >
              <div role="row" className="grid grid-cols-7">
                {weekdays.map((name, i) => (
                  <div
                    key={i}
                    role="columnheader"
                    aria-label={weekdayNames[i]}
                    className="pb-1 text-center text-xs font-medium text-muted"
                  >
                    {name}
                  </div>
                ))}
              </div>
              {[0, 1, 2, 3, 4, 5].map((row) => (
                <div key={row} role="row" className="grid grid-cols-7">
                  {cells.slice(row * 7, row * 7 + 7).map((date) => {
                    const outside = monthOf(date) !== month;
                    const disabled = date < min || date > max;
                    const inside = date >= lo && date <= hi;
                    const edge = date === lo || date === hi;
                    return (
                      <div
                        key={date}
                        role="gridcell"
                        aria-selected={inside}
                        className={cn(
                          "py-px",
                          inside && !outside && "bg-pale",
                          date === lo && "rounded-l-md",
                          date === hi && "rounded-r-md",
                          outside && "invisible",
                        )}
                      >
                        <button
                          type="button"
                          data-date={date}
                          tabIndex={date === tabbable ? 0 : -1}
                          disabled={disabled || outside}
                          aria-label={show(date, { dateStyle: "full" })}
                          aria-current={date === max ? "date" : undefined}
                          onClick={() => pick(date)}
                          onMouseEnter={() => start && setHover(date)}
                          onFocus={() => setFocus(date)}
                          className={cn(
                            "h-8 min-h-0 w-full rounded-md transition-none border-0 bg-transparent p-0 text-sm font-normal text-ink tabular-nums hover:bg-bg focus-visible:outline-2 focus-visible:outline-purple disabled:cursor-default disabled:text-muted/45 disabled:hover:bg-transparent",
                            inside && "text-purple hover:bg-purple/10",
                            edge &&
                              "bg-accent font-semibold text-white hover:bg-accent",
                            date === max && !edge && "font-semibold",
                          )}
                        >
                          {Number(date.slice(8))}
                        </button>
                      </div>
                    );
                  })}
                </div>
              ))}
            </div>
            <div className="mt-2 flex items-center justify-between border-t border-line pt-2 text-xs text-muted">
              <span>
                {start
                  ? "Choose the end date"
                  : days === 1
                    ? "1 day"
                    : days + " days"}
              </span>
              <span>UTC</span>
            </div>
          </div>,
          trigger.current?.closest("dialog") ?? document.body,
        )}
    </>
  );
}

function MonthButton({
  label,
  disabled,
  onClick,
  children,
}: {
  label: string;
  disabled: boolean;
  onClick: () => void;
  children: React.ReactNode;
}) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      disabled={disabled}
      onClick={onClick}
      className="size-7 min-h-0 rounded-md border-0 bg-transparent p-0 text-muted hover:bg-bg hover:text-ink disabled:opacity-35 disabled:hover:bg-transparent [&_svg]:size-4"
    >
      {children}
    </button>
  );
}
