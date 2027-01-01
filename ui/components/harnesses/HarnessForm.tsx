import type { ReactNode } from "react";
import type { Machine } from "../../lib/hosts";
import { DialogActions } from "../Dialog";
import { SelectField } from "../FilterMenu";
import { alert, cn, member, members, primary } from "../ui";
import { EffortField } from "./EffortField";
import { HarnessLogo } from "./HarnessLogo";
import { ModelField } from "./ModelField";

/** A harness that is installed on a machine. */
export type Installed = {
  name: string;
  /** The model in its settings. */
  usual?: string | null;
  /** How much its models can think. Missing if nobody can choose. */
  efforts?: string[];
  /** The one in its settings. */
  thinks?: string | null;
  /** Its list of models says which ones each can have. */
  varies?: boolean;
};

const label = "mt-0 mb-1.5 block font-medium";

/** What goes in a dialog that has harnesses answer a prompt: what they get,
 * which ones, and with which model. */
export function HarnessForm({
  machine,
  title,
  prompt,
  setPrompt,
  original,
  placeholder,
  longest,
  hint,
  harnesses,
  many = false,
  chosen,
  choose,
  models,
  setModel,
  efforts,
  setEffort,
  children,
  error,
  note,
  action,
  ready = true,
  start,
  close,
}: {
  machine: Machine;
  /** What to call the prompt. */
  title: string;
  prompt: string;
  setPrompt: (prompt: string) => void;
  /** The prompt before someone changed it. */
  original?: string;
  placeholder?: string;
  /** The most characters of a prompt. */
  longest?: number;
  hint?: ReactNode;
  /** Missing until the machine answers. */
  harnesses?: Installed[];
  /** Whether several can answer. */
  many?: boolean;
  chosen: string[];
  choose: (names: string[]) => void;
  /** By harness. An older RigRune only knows the default ones. */
  models?: Record<string, string>;
  setModel: (harness: string, model: string) => void;
  /** By harness. */
  efforts: Record<string, string>;
  setEffort: (harness: string, effort: string) => void;
  children?: ReactNode;
  error?: string;
  /** Shown beside the buttons, such as what this costs. */
  note?: ReactNode;
  /** The button that starts it. */
  action: string;
  ready?: boolean;
  start: () => void;
  close: () => void;
}) {
  const one = harnesses?.find(({ name }) => name === chosen[0]);
  const model = ({ name, usual }: Installed, id?: string) =>
    models && (
      <ModelField
        // Each harness has its own list.
        key={name}
        id={id}
        machine={machine}
        harness={name}
        usual={usual}
        value={models[name] ?? ""}
        onChange={(value) => setModel(name, value)}
      />
    );
  const effort = (harness: Installed) => (
    <EffortField
      key={harness.name}
      machine={machine}
      harness={harness}
      model={models?.[harness.name] ?? ""}
      value={efforts[harness.name] ?? ""}
      onChange={(value) => setEffort(harness.name, value)}
    />
  );
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        if (ready && chosen.length && prompt.trim()) start();
      }}
    >
      <div className="flex items-baseline justify-between gap-3">
        <label className={label} htmlFor="harness-prompt">
          {title}
        </label>
        {original !== undefined && prompt !== original && (
          <button
            type="button"
            className="min-h-0 rounded-sm p-0 text-sm font-normal text-purple hover:bg-transparent hover:underline"
            onClick={() => setPrompt(original)}
          >
            Use the original
          </button>
        )}
      </div>
      <textarea
        id="harness-prompt"
        autoFocus
        className="block h-24 min-h-20 [font-family:inherit] text-sm"
        value={prompt}
        placeholder={placeholder}
        maxLength={longest}
        onChange={(e) => setPrompt(e.target.value)}
      />
      {hint && <p className="mt-1.5 mb-0 text-sm text-muted">{hint}</p>}
      <div className="mt-4">
        {!harnesses ? (
          !error && <p className="m-0 text-muted">Looking for harnesses…</p>
        ) : !harnesses.length ? (
          <p className="m-0 text-muted">
            No harness is installed here. Install one first, such as Codex or
            Claude Code.
          </p>
        ) : many ? (
          <>
            <div className="flex gap-2 pr-1.5 text-sm">
              <h3 className={cn(label, "flex-1 text-sm text-ink")}>
                Harnesses
              </h3>
              {chosen.length > 0 && (
                <>
                  {models && <span className={cn(label, "w-44")}>Model</span>}
                  {harnesses.some(
                    ({ name, efforts }) => efforts && chosen.includes(name),
                  ) && <span className={cn(label, "w-44")}>Effort</span>}
                </>
              )}
            </div>
            <div
              className={cn(
                members,
                "max-h-[calc(39vh/var(--ui-scale))] rounded-lg border border-line p-1",
              )}
            >
              {harnesses.map((harness) => {
                const { name } = harness;
                const on = chosen.includes(name);
                return (
                  <div key={name} className="flex h-8 items-center gap-2">
                    <label className={cn(member, "min-w-0 flex-1 py-1")}>
                      <input
                        type="checkbox"
                        checked={on}
                        onChange={() =>
                          choose(
                            on
                              ? chosen.filter((other) => other !== name)
                              : [...chosen, name],
                          )
                        }
                      />
                      <HarnessLogo name={name} className="size-4" />
                      <span className="truncate">{name}</span>
                    </label>
                    {on && (
                      <div className="w-44 flex-none [&_input]:h-7 [&_input]:min-h-7">
                        {model(harness)}
                      </div>
                    )}
                    {on && (
                      <div className="w-44 flex-none pr-0.5 [&_button]:h-7 [&_button]:min-h-7">
                        {harness.efforts && effort(harness)}
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          </>
        ) : (
          <div
            className={cn(
              "grid gap-3",
              one?.efforts ? "grid-cols-[1fr_1.2fr_1fr]" : "grid-cols-2",
            )}
          >
            <div className="min-w-0">
              <span className={label}>Harness</span>
              <SelectField
                label="Harness"
                value={chosen[0] ?? ""}
                options={harnesses.map(({ name }) => ({
                  value: name,
                  label: name,
                  icon: <HarnessLogo name={name} />,
                }))}
                onChange={(name) => choose([name])}
              />
            </div>
            {one && models && (
              <div className="min-w-0">
                <label className={label} htmlFor="harness-model">
                  Model
                </label>
                {model(one, "harness-model")}
              </div>
            )}
            {one?.efforts && (
              <div className="min-w-0">
                <span className={label}>Effort</span>
                {effort(one)}
              </div>
            )}
          </div>
        )}
      </div>
      {children}
      {error && (
        <p role="alert" className={cn(alert, "mt-3 mb-0 text-sm")}>
          {error}
        </p>
      )}
      <DialogActions
        cancel={close}
        note={note && <span className="text-sm text-muted">{note}</span>}
      >
        <button
          className={primary}
          disabled={!ready || !chosen.length || !prompt.trim()}
        >
          {action}
        </button>
      </DialogActions>
    </form>
  );
}
