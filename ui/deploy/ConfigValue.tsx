import { useState } from "react";
import { Dialog, DialogActions } from "../components/Dialog";
import { primary } from "../components/ui";
import type { Spot } from "./Config";
import { fallback } from "./sharedConfig";

/** Asks for a value that isn't in a list. */
export function ConfigValue({
  spot: { setting, harness },
  value,
  choose,
  close,
}: {
  spot: Spot;
  value: string;
  choose: (value: string) => void;
  close: () => void;
}) {
  const number = setting.kind === "days";
  const [text, setText] = useState(
    value === fallback || (number && !+value) ? "" : value,
  );
  return (
    <Dialog
      title={`${setting.name} in ${harness ?? "every harness"}`}
      close={close}
    >
      <form
        onSubmit={(e) => {
          e.preventDefault();
          choose(number ? String(+text) : text.trim());
          close();
        }}
      >
        <label className="mt-2 block font-medium">
          {number ? "Days" : setting.name}
          <input
            autoFocus
            className="mt-1.5"
            type={number ? "number" : "text"}
            min={number ? 1 : undefined}
            max={number ? 36500 : undefined}
            value={text}
            required
            pattern={number ? undefined : ".*\\S.*"}
            spellCheck={false}
            autoComplete="off"
            onChange={(e) => setText(e.target.value)}
          />
        </label>
        <p className="mt-2 mb-0 text-sm leading-relaxed text-muted">
          {setting.about}
        </p>
        <DialogActions cancel={close}>
          <button className={primary}>Choose</button>
        </DialogActions>
      </form>
    </Dialog>
  );
}
