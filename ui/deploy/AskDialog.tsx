import { useEffect, useState } from "react";
import { Dialog } from "../components/Dialog";
import {
  HarnessForm,
  type Installed,
} from "../components/harnesses/HarnessForm";
import { change, cn } from "../components/ui";
import { call } from "../lib/hosts";
import { useStored } from "../lib/stored";
import type { Place } from "./DeploymentLocations";
import type { Question } from "./suggestions";

/** What RigRune asks unless someone changes it, and what goes with it. */
type Asking = {
  prompt: string;
  longest: number;
  /** What a harness gets to know about the project. */
  about: string;
  /** With the model that RigRune would choose. */
  harnesses: (Installed & { model?: string | null })[];
};
/** The last harness, and the model of each. */
type Last = { harness?: string; models?: Record<string, string> };

const isLast = (value: unknown): value is Last =>
  typeof value === "object" && value !== null;
/** What people wrote, by place, for when they ask again. */
const written = new Map<string, string>();

/** Asks a harness for more suggestions, in someone's own words if they want. */
export function AskDialog({
  place,
  names,
  first,
  ask,
  close,
}: {
  place: Place;
  /** The harnesses that people didn't hide. */
  names: string[];
  /** The harnesses to ask before others. */
  first: string[];
  ask: (question: Question) => void;
  close: () => void;
}) {
  const { machine } = place.station;
  const { key, project } = place;
  const [asking, setAsking] = useState<Asking>();
  const [error, setError] = useState("");
  const [prompt, setPrompt] = useState(written.get(key));
  const [last, setLast] = useStored<Last>("deploy:ask", {}, isLast);
  useEffect(() => {
    let live = true;
    call<Asking>(machine, { action: "asking", folder: project })
      .then((data) => live && setAsking(data))
      .catch((e) => live && setError(String(e).replace(/^Error: /, "")));
    return () => {
      live = false;
    };
  }, [machine, project]);

  const installed = asking?.harnesses ?? [];
  const able = names.flatMap(
    (name) => installed.find((h) => h.name === name) ?? [],
  );
  const chosen =
    able.find(({ name }) => name === last.harness) ??
    able.find(({ name }) => first.includes(name)) ??
    able[0];
  const models = Object.fromEntries(
    able.map(({ name, model }) => [name, last.models?.[name] ?? model ?? ""]),
  );
  const harness = chosen?.name ?? "";
  const original = asking?.prompt;
  const text = prompt ?? original ?? "";
  return (
    <Dialog title="Ask a harness" close={close}>
      <HarnessForm
        machine={machine}
        title="What to look for"
        prompt={text}
        setPrompt={setPrompt}
        original={original}
        longest={asking?.longest}
        harnesses={asking && able}
        chosen={harness ? [harness] : []}
        choose={([next]) => setLast({ ...last, harness: next })}
        models={models}
        setModel={(name, model) =>
          setLast({ ...last, models: { ...last.models, [name]: model } })
        }
        error={error}
        note="This uses your quota."
        action={`Ask ${harness}`.trim()}
        start={() => {
          const own = text.trim() !== original;
          if (own) written.set(key, text);
          else written.delete(key);
          ask({
            harness,
            model: models[harness],
            prompt: own ? text.trim() : undefined,
          });
          close();
        }}
        close={close}
      >
        {asking && (
          <details className="mt-3">
            <summary>What else it gets</summary>
            <p className="mt-0 mb-2 text-sm leading-relaxed text-muted">
              The names of your collections, then the names and descriptions of
              what is in those it chooses. And this about the project:
            </p>
            <p
              className={cn(
                change,
                "m-0 max-h-48 overflow-auto text-xs leading-relaxed whitespace-pre-wrap",
              )}
            >
              {asking.about}
            </p>
          </details>
        )}
      </HarnessForm>
    </Dialog>
  );
}
