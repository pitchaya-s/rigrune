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
  /** With the model and the effort that RigRune would choose. */
  harnesses: (Installed & {
    model?: string | null;
    effort?: string | null;
    /** The effort for when it reads the project. */
    reading?: string | null;
  })[];
  /** Whether one can look through the project. An older RigRune can't. */
  read?: boolean;
};
/** The last harness, and the model and the effort of each. */
type Last = {
  harness?: string;
  models?: Record<string, string>;
  efforts?: Record<string, string>;
};

const isLast = (value: unknown): value is Last =>
  typeof value === "object" && value !== null;
/** What people wrote, by place, for when they ask again. */
const written = new Map<string, string>();
/** The places whose files someone showed to a harness. */
const shown = new Set<string>();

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
  const [read, setRead] = useState(shown.has(key));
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
  const reads = !!asking?.read && read;
  const efforts = Object.fromEntries(
    able.map(({ name, effort, reading }) => [
      name,
      last.efforts?.[name] ?? (reads ? reading : effort) ?? "",
    ]),
  );
  const harness = chosen?.name ?? "";
  const thinks = !!chosen?.efforts;
  const original = asking?.prompt;
  const text = prompt ?? original ?? "";
  return (
    <Dialog title="Ask harness" close={close} className="w-[580px]">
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
        efforts={efforts}
        setEffort={(name, effort) =>
          setLast({ ...last, efforts: { ...last.efforts, [name]: effort } })
        }
        error={error}
        note="This uses your quota."
        action={`Ask ${harness}`.trim()}
        start={() => {
          const own = text.trim() !== original;
          if (own) written.set(key, text);
          else written.delete(key);
          if (reads) shown.add(key);
          else shown.delete(key);
          ask({
            harness,
            model: models[harness],
            effort: thinks ? efforts[harness] : undefined,
            read: reads || undefined,
            prompt: own ? text.trim() : undefined,
          });
          close();
        }}
        close={close}
      >
        {asking?.read && (
          <label className="mt-4 flex items-start gap-2.5">
            <input
              type="checkbox"
              className="mt-0.5"
              checked={read}
              onChange={(e) => setRead(e.target.checked)}
            />
            <span className="min-w-0">
              <span className="block font-medium">Let it read the project</span>
              <span className="mt-0.5 block text-sm leading-relaxed font-normal text-muted">
                It gets a copy of the text files, without keys and what Git
                ignores. This takes longer and uses more quota.
              </span>
            </span>
          </label>
        )}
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
