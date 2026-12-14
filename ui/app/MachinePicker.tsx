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
import {
  alert,
  cn,
  line,
  menuHeading,
  menuPanel,
  menuRule,
  outline,
  primary,
} from "../components/ui";

// Rows in the panel: a machine to switch to, or an action.
const row =
  "flex min-h-8.5 w-full items-center gap-2.25 rounded-sm px-2.5 py-0 text-left focus-visible:-outline-offset-2 [&_svg]:size-3.75 [&_svg]:flex-none [&_svg]:text-muted";

export type MachineActions = {
  busy: boolean;
  problem: string;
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

// The sidebar machine switcher. It is a popover rather than a menu because it
// holds a form for adding a machine.
export function MachineMenu({
  busy,
  problem,
  connect,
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
  const [adding, setAdding] = useState(false);
  const [failed, setFailed] = useState(false);
  const shownError = useRef(false);
  const open = !!at;
  const host = machine.alias || "This computer";
  function show() {
    const r = trigger.current!.getBoundingClientRect();
    setAt({ left: r.left, top: r.bottom + 6, width: r.width });
    setAdding(false);
    setFailed(false);
  }
  function hide(restore = true) {
    setAt(undefined);
    setAdding(false);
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
    if (adding) panel.current?.querySelector("input")?.focus();
  }, [adding]);
  // Escape steps back from the form first. It is handled on the document
  // because a disabled button can drop focus out of the panel mid-connect.
  const escape = useRef(() => {});
  escape.current = () => {
    if (!adding) return hide();
    setAdding(false);
    setFailed(false);
    requestAnimationFrame(() =>
      panel.current?.querySelector<HTMLElement>("[data-add]")?.focus(),
    );
  };
  useEffect(() => {
    if (!open) return;
    function esc(e: globalThis.KeyboardEvent) {
      if (e.key !== "Escape") return;
      e.preventDefault();
      escape.current();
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
      const box = panel.current;
      (
        box?.querySelector("input") ??
        box?.querySelector<HTMLElement>("[aria-current='true']")
      )?.focus();
    });
  }
  function keys(e: KeyboardEvent<HTMLDivElement>) {
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    if ((e.target as Element).tagName === "INPUT") return;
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
        className="mb-2.5 w-full justify-start gap-2.25 rounded-lg border border-(--rail-machine-border) bg-(--rail-machine) px-2.75 py-2.25 text-sm text-ink hover:border-(--rail-accent) hover:bg-bg aria-expanded:border-(--rail-accent) aria-expanded:bg-bg"
        aria-label={"Machine: " + host}
        aria-haspopup="dialog"
        aria-expanded={open}
        aria-controls={open ? id : undefined}
        title={host}
        disabled={busy && !open}
        onClick={() => (open ? hide() : show())}
      >
        {machine.alias ? <Server /> : <Monitor />}
        <span>{host}</span>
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
            {adding ? (
              <ConnectForm
                busy={busy}
                known={known}
                choose={choose}
                problem={failed ? problem : ""}
                cancel={() => {
                  setAdding(false);
                  setFailed(false);
                }}
              />
            ) : (
              <>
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
                  data-add
                  className={cn(row, "enabled:hover:bg-bg")}
                  disabled={busy}
                  onClick={() => {
                    setAdding(true);
                    setFailed(false);
                  }}
                >
                  <Plus />
                  <span className="flex-1">Add machine…</span>
                </button>
              </>
            )}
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
                "min-w-0 flex-1 aria-[current]:font-[590] aria-[current]:text-purple aria-[current]:[&_svg]:text-current",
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

export function ConnectForm({
  known,
  busy,
  choose,
  problem,
  cancel,
}: Choices & { problem?: string; cancel?: () => void }) {
  const [alias, setAlias] = useState("");
  return (
    <form
      className="px-1.5 pt-1 pb-1.5"
      onSubmit={(e) => {
        e.preventDefault();
        const name = alias.trim();
        void choose(known.find((m) => m.alias === name) ?? { alias: name });
      }}
    >
      <label className="mx-0 mt-0.5 mb-0 block text-[12.5px] font-[550]">
        SSH alias or hostname
        <input
          className="mt-1.5"
          value={alias}
          required
          placeholder="build-server"
          spellCheck={false}
          autoComplete="off"
          onChange={(e) => setAlias(e.target.value)}
        />
      </label>
      <p className="mx-0 mt-1.5 mb-0 text-xs leading-[1.45]">
        Use a trusted host key and a matching RigRune CLI on the remote PATH.
      </p>
      {problem && (
        <p
          role="alert"
          className={cn(alert, "mx-0 mt-2 mb-0 text-xs leading-[1.45]")}
        >
          {problem}
        </p>
      )}
      <div className={cn(line, "mt-2.5 justify-end gap-2")}>
        {cancel && (
          <button
            type="button"
            className={cn(outline, "m-0 min-h-8")}
            onClick={cancel}
          >
            Cancel
          </button>
        )}
        <button
          className={cn(primary, "m-0 min-h-8")}
          disabled={busy || !alias.trim()}
        >
          {busy ? "Connecting…" : "Connect"}
        </button>
      </div>
    </form>
  );
}
