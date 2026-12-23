import { SelectField } from "../components/FilterMenu";
import { alert } from "../components/ui";

export type Setting = {
  key: string;
  label: string;
  choices: string[];
  value: string | null;
};
type Props = {
  fields: Setting[];
  changes: Record<string, string>;
  change: (next: Record<string, string>) => void;
};

export function SettingsFields({ fields, changes, change }: Props) {
  return (
    <>
      <p>
        These settings apply to this file. Project trust, profiles and managed
        policies may override them. Use the text editor for other values.
      </p>
      {fields.map(({ key, label, choices, value }) => {
        const original = value ?? "";
        const selected = changes[key] ?? original;
        function update(input: string) {
          const next = { ...changes };
          if (input === original) delete next[key];
          else next[key] = input;
          change(next);
        }
        return (
          <label key={key}>
            {label} <code className="ml-1 text-xs text-muted">{key}</code>
            {choices.length ? (
              <SelectField
                label={`${label} · ${key}`}
                className="mt-1.5"
                value={selected}
                onChange={update}
                options={
                  choices.includes(original)
                    ? choices
                    : [
                        { value: original, label: original || "Unset" },
                        ...choices,
                      ]
                }
              />
            ) : (
              <input
                value={selected}
                placeholder="Unset"
                maxLength={512}
                onChange={(e) => update(e.target.value)}
              />
            )}
          </label>
        );
      })}
      {(changes.sandbox_mode ||
        changes.approval_policy ||
        changes["permissions.defaultMode"]) && (
        <p className={alert}>
          Review the access this grants. Changing permissions can let an agent
          run commands or change files without prompting.
        </p>
      )}
    </>
  );
}
