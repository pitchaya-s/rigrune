import { forgetMachine } from "../deploy/stations";
import {
  Check,
  ChevronDown,
  Monitor,
  Plus,
  Server,
  Settings2,
  X,
} from "lucide-react";
import {
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type KeyboardEvent,
} from "react";
import { createPortal } from "react-dom";
import { type Machine, local } from "../lib/hosts";
import { alert, cn, menuHeading, menuPanel, menuRule } from "../components/ui";

// Rows in the panel: a machine to switch to, or an action.
const row =
  "flex min-h-8.5 w-full items-center gap-2.25 rounded-sm px-2.5 py-0 text-left focus-visible:-outline-offset-2 [&_svg]:size-3.75 [&_svg]:flex-none [&_svg]:text-muted";

export type MachineActions = {
  busy: boolean;
  problem: string;
  addMachine: () => void;
  connect: (m: Machine) => Promise<boolean>;
  known: Machine[];
  machine: Machine;
  remember: (m: Machine[]) => void;
};
type Props = MachineActions & {
  manage: () => void;
  // Clears a connection error once it has been shown here.
  dismiss: () => void;
};

export function MachineMenu({
  busy,
  problem,
  connect,
  addMachine,
  known,
  machine,
  remember,
  manage,
  dismiss,
}: Props) {
  const id = useId();
  const trigger = useRef<HTMLButtonElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const [at, setAt] = useState<{ left: number; top: number; width: number }>();
  const [failed, setFailed] = useState(false);
  const shownError = useRef(false);
  const open = !!at;
  const host = machine.alias || "This computer";
  function show() {
    const r = trigger.current!.getBoundingClientRect();
    setAt({ left: r.left, top: r.bottom + 6, width: r.width });
    setFailed(false);
  }
  function hide(restore = true) {
    setAt(undefined);
    if (shownError.current) dismiss();
    shownError.current = false;
    // The sidebar is inert while connecting, so wait for it to be enabled.
    // Skip it if the user has already moved on to another control.
    if (restore)
      requestAnimationFrame(() => {
        const now = document.activeElement;
        if (!now || now === document.body) trigger.current?.focus();
      });
  }
  useLayoutEffect(() => {
    if (open)
      panel.current
        ?.querySelector<HTMLElement>("[aria-current='true'], button")
        ?.focus();
  }, [open]);
  useEffect(() => {
    if (!open) return;
    function esc(e: globalThis.KeyboardEvent) {
      if (e.key !== "Escape") return;
      e.preventDefault();
      hide();
    }
    function outside(e: Event) {
      const target = e.target as Node;
      if (
        !panel.current?.contains(target) &&
        !trigger.current?.contains(target)
      )
        hide(false);
    }
    const leave = () => hide(false);
    document.addEventListener("keydown", esc);
    document.addEventListener("pointerdown", outside, true);
    document.addEventListener("focusin", outside, true);
    window.addEventListener("resize", leave);
    return () => {
      document.removeEventListener("keydown", esc);
      document.removeEventListener("pointerdown", outside, true);
      document.removeEventListener("focusin", outside, true);
      window.removeEventListener("resize", leave);
    };
  }, [open]);
  async function choose(next: Machine) {
    setFailed(false);
    if (await connect(next)) return hide();
    setFailed(true);
    shownError.current = true;
    requestAnimationFrame(() => {
      panel.current
        ?.querySelector<HTMLElement>("[aria-current='true']")
        ?.focus();
    });
  }
  function keys(e: KeyboardEvent<HTMLDivElement>) {
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    const items = [
      ...panel.current!.querySelectorAll<HTMLElement>(
        "[data-item]:not(:disabled)",
      ),
    ];
    const at = items.indexOf(document.activeElement as HTMLElement);
    const next = e.key === "ArrowDown" ? at + 1 : at < 0 ? -1 : at - 1;
    items[(next + items.length) % items.length]?.focus();
    e.preventDefault();
  }
  return (
    <>
      <button
        ref={trigger}
        className="h-8 justify-start gap-1.5 rounded-md border border-(--rail-machine-border) bg-(--rail-machine) px-2 py-0 text-xs text-ink hover:border-(--rail-accent) hover:bg-bg aria-expanded:border-(--rail-accent) aria-expanded:bg-bg [&_svg]:size-3.75"
        aria-label={"Machine: " + host}
        aria-haspopup="dialog"
        aria-expanded={open}
        aria-controls={open ? id : undefined}
        title={host}
        disabled={busy && !open}
        onClick={() => (open ? hide() : show())}
      >
        {machine.alias ? (
          <Server />
        ) : (
          <Monitor className="@max-[222px]:hidden" />
        )}
        <span className="truncate">{host}</span>
        <ChevronDown
          className={cn(
            "ml-auto [transition:rotate_0.15s]",
            open && "rotate-180",
          )}
        />
      </button>
      {at &&
        createPortal(
          <div
            ref={panel}
            id={id}
            role="dialog"
            aria-label="Machines"
            className={menuPanel}
            style={{
              left: at.left,
              top: at.top,
              minWidth: Math.max(at.width, 264),
            }}
            onKeyDown={keys}
          >
            <div className={menuHeading}>Machines</div>
            <MachineList
              machine={machine}
              known={known}
              remember={remember}
              busy={busy}
              choose={choose}
              onCurrent={hide}
            />
            <hr className={menuRule} />
            {failed && problem && (
              <p
                role="alert"
                className={cn(alert, "mx-1 mt-0 mb-1.25 text-xs")}
              >
                {problem}
              </p>
            )}
            <button
              data-item
              className={cn(row, "enabled:hover:bg-bg")}
              aria-haspopup="dialog"
              disabled={busy}
              onClick={() => {
                hide(false);
                trigger.current?.focus();
                addMachine();
              }}
            >
              <Plus />
              <span className="flex-1">Add machine</span>
            </button>
            <button
              data-item
              className={cn(row, "enabled:hover:bg-bg")}
              onClick={() => {
                hide(false);
                manage();
              }}
            >
              <Settings2 />
              <span className="flex-1">Manage machines</span>
            </button>
          </div>,
          document.body,
        )}
    </>
  );
}

type Choices = {
  choose: (next: Machine) => void;
  known: Machine[];
  busy: boolean;
};

export function MachineList({
  machine,
  known,
  remember,
  busy,
  choose,
  onCurrent,
}: Choices &
  Pick<MachineActions, "machine" | "remember"> & { onCurrent?: () => void }) {
  const choices: { machine: Machine; label: string }[] = [
    { machine: local, label: "This computer" },
    ...known.map((m) => ({ machine: m, label: m.alias! })),
  ];
  return (
    <ul className="m-0 list-none p-0">
      {choices.map(({ machine: m, label }) => {
        const current = (m.alias ?? "") === (machine.alias ?? "");
        return (
          <li
            key={label}
            className="group flex items-center rounded-sm focus-within:bg-bg hover:bg-bg"
          >
            <button
              data-item
              className={cn(
                row,
                "min-w-0 flex-1 aria-[current]:font-medium aria-[current]:text-purple aria-[current]:[&_svg]:text-current",
              )}
              title={m.identity}
              aria-current={current || undefined}
              disabled={busy}
              onClick={() => (current ? onCurrent?.() : void choose(m))}
            >
              {m.alias ? <Server /> : <Monitor />}
              <span className="flex-1">{label}</span>
              {current && <Check />}
            </button>
            {m.alias && (
              <button
                className={cn(
                  "mr-0.75 grid size-7 place-items-center p-0 focus-visible:-outline-offset-2 [&_svg]:size-3.75 [&_svg]:text-muted hover:[&_svg]:text-danger",
                  onCurrent &&
                    "opacity-0 group-focus-within:enabled:opacity-100 group-hover:enabled:opacity-100 focus-visible:opacity-100",
                )}
                disabled={busy || current}
                title={
                  current
                    ? "Switch to another machine before forgetting this one"
                    : "Forget " + m.alias
                }
                aria-label={"Forget " + m.alias}
                onClick={() => {
                  forgetMachine(m);
                  remember(known.filter((x) => x.alias !== m.alias));
                }}
              >
                <X />
              </button>
            )}
          </li>
        );
      })}
    </ul>
  );
}
