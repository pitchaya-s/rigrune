import { Check, ChevronDown, RefreshCw } from "lucide-react";
import { useId, useRef, useState, type KeyboardEvent } from "react";
import { createPortal } from "react-dom";
import type { Machine } from "../../lib/hosts";
import { cn, menuList, menuOption } from "../ui";
import { usePopup } from "../usePopup";
import { matching, modelsOf, type Model } from "./models";

/** The row of the model that is chosen now, wherever that is. */
const current = -2;

/** The model of a harness: one that it lists, or any other name. Nothing means
 * the one that it usually has. */
export function ModelField({
  id: field,
  machine,
  harness,
  usual,
  required = false,
  autoFocus,
  value,
  onChange,
  className,
}: {
  id?: string;
  machine: Machine;
  harness: string;
  /** The model in its settings. */
  usual?: string | null;
  /** Leaving it to the harness is no choice. */
  required?: boolean;
  autoFocus?: boolean;
  value: string;
  onChange: (model: string) => void;
  className?: string;
}) {
  const id = useId();
  const [models, setModels] = useState<Model[]>();
  const [problem, setProblem] = useState("");
  /** The row that Enter chooses, or -1 to keep what someone typed. */
  const [cursor, setCursor] = useState<number>();
  // Only what someone types now narrows the list, not what was there.
  const [typing, setTyping] = useState(false);
  const input = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const open = cursor !== undefined;
  const narrowed = typing && !!value.trim();
  const found = narrowed ? matching(models ?? [], value) : (models ?? []);
  const rows: Model[] =
    narrowed || required
      ? found
      : [{ id: "", name: usual || undefined }, ...found];
  const index =
    cursor === current
      ? rows.findIndex((model) => model.id === value)
      : Math.min(cursor ?? -1, rows.length - 1);
  const close = () => {
    setCursor(undefined);
    setTyping(false);
  };
  usePopup({
    open,
    close,
    anchor: input,
    menu: list,
    index,
    count: rows.length,
  });

  function load() {
    if (models) return;
    setProblem("");
    modelsOf(machine, harness).then(setModels, (e) =>
      setProblem(String(e).replace(/^Error: /, "")),
    );
  }
  function show() {
    load();
    setCursor(current);
  }
  function choose(model: Model) {
    onChange(model.id);
    close();
  }
  function keys(e: KeyboardEvent) {
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    if (e.key === "ArrowDown")
      if (open) setCursor(Math.min(rows.length - 1, index + 1));
      else show();
    else if (e.key === "ArrowUp" && open) setCursor(Math.max(0, index - 1));
    else if (e.key === "Enter" && open)
      if (index >= 0) choose(rows[index]);
      else close();
    else if (e.key === "Escape" && open) close();
    else return;
    e.preventDefault();
    e.stopPropagation();
  }
  const note = problem
    ? problem
    : !models
      ? `Asking ${harness} for its models…`
      : narrowed && !found.length
        ? `${harness} doesn’t list this. It gets the name as you typed it.`
        : "";
  return (
    <span className={cn("relative block font-normal", className)}>
      <input
        ref={input}
        id={field}
        role="combobox"
        aria-label={`Model of ${harness}`}
        aria-autocomplete="list"
        aria-expanded={open}
        aria-controls={open ? id : undefined}
        aria-activedescendant={
          open && index >= 0 ? `${id}-${index}` : undefined
        }
        className="h-9 truncate py-0 pr-8 pl-2.5 text-sm text-ink"
        value={value}
        placeholder={
          required ? undefined : usual ? `Usual model, ${usual}` : "Usual model"
        }
        required={required}
        pattern={required ? ".*\\S.*" : undefined}
        autoFocus={autoFocus}
        title={value || undefined}
        spellCheck={false}
        autoComplete="off"
        onClick={() => (open ? close() : show())}
        onKeyDown={keys}
        onBlur={close}
        onChange={(e) => {
          load();
          setTyping(true);
          setCursor(-1);
          onChange(e.target.value);
        }}
      />
      <ChevronDown
        aria-hidden="true"
        className="pointer-events-none absolute top-1/2 right-2.5 size-3.5 -translate-y-1/2 text-muted"
      />
      {open &&
        createPortal(
          <div
            ref={list}
            role="listbox"
            id={id}
            aria-label={`Models of ${harness}`}
            onMouseDown={(e) => e.preventDefault()}
            className={menuList}
          >
            {rows.map((model, i) => (
              <div
                key={model.id}
                role="option"
                id={`${id}-${i}`}
                aria-selected={model.id === value}
                data-focused={i === index}
                onClick={() => choose(model)}
                onMouseMove={() => setCursor(i)}
                className={cn(menuOption, "py-1.5")}
              >
                <span className="flex-1">
                  {model.id || "Usual model"}
                  {model.name && (
                    <small className="ml-2 text-xs font-normal text-muted">
                      {model.name}
                    </small>
                  )}
                </span>
                {model.id === value && <Check className="ml-1.25 w-3.75" />}
              </div>
            ))}
            {note && (
              <p
                role="status"
                className="m-0 flex max-w-80 items-center gap-2 px-2.5 py-2 text-sm text-muted"
              >
                {!models && !problem && (
                  <RefreshCw className="size-3.5 flex-none animate-spin" />
                )}
                {note}
              </p>
            )}
          </div>,
          // Modal dialogs keep everything outside their subtree inert.
          input.current?.closest("dialog") ?? document.body,
        )}
    </span>
  );
}
