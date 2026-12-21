import { hasConfigEntry } from "./inspection";
import { usePreferences } from "../settings/preferences";
import { useEffect, useRef, useState } from "react";
import { basicSetup } from "codemirror";
import { EditorView } from "@codemirror/view";
import { Compartment, EditorState } from "@codemirror/state";
import { StreamLanguage } from "@codemirror/language";
import { oneDark } from "@codemirror/theme-one-dark";
import { isDark } from "../lib/theme";
import { markdown } from "@codemirror/lang-markdown";
import { json } from "@codemirror/lang-json";
import { toml } from "@codemirror/legacy-modes/mode/toml";
import { diffLines } from "diff";
import type { Snapshot, Plan, Resource } from "../lib/types";
import { call, type Machine } from "../lib/hosts";

import { SettingsFields, type Setting } from "./SettingsFields";
import {
  alert,
  cn,
  line,
  outline,
  primary,
  seg,
  segButton,
} from "../components/ui";

type Document = {
  fields: Setting[];
  path: string;
  revision: string;
  text: string;
  editable: boolean;
  private?: boolean;
  /** Only this resource's entry, not the whole file. */
  entry?: boolean;
};
type Props = {
  machine: Machine;
  item: Pick<Resource, "id" | "name" | "kind" | "path"> & { config?: boolean };
  done: (snapshot: Snapshot) => void;
  lock: (dirty: boolean) => void;
};
export default function Editor({ machine, item, done, lock }: Props) {
  const {
    wrap: [wrap],
    fontSize: [fontSize],
    showPrivate: [showPrivate],
  } = usePreferences();
  const [doc, setDoc] = useState<Document>();
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [fieldsOpen, setFieldsOpen] = useState(false);
  const [changes, setChanges] = useState<Record<string, string>>({});
  const [draft, setDraft] = useState("");
  const [review, setReview] = useState("");
  const holder = useRef<HTMLDivElement>(null);
  const [attempt, retry] = useState(0);
  // MCP servers and hooks share files with other settings. Open on their own
  // entry, and fall back to the whole file when it has no separate entry.
  const scoped = !item.config && hasConfigEntry(item.kind);
  const [entry, setEntry] = useState(scoped);
  const [fileOnly, setFileOnly] = useState(!scoped);
  useEffect(() => {
    let active = true;
    setError("");
    setDoc(undefined);
    call<Document>(
      machine,
      item.config
        ? { action: "mcpconfig", id: item.id }
        : { action: "inspect", id: item.id, private: showPrivate, entry },
    )
      .then((data) => {
        if (!active) return;
        setDoc(data);
        setDraft(data.text);
        setChanges({});
        setFieldsOpen(false);
        setReview("");
      })
      .catch((e) => {
        if (!active) return;
        if (entry && /No separate entry/.test(String(e))) {
          setFileOnly(true);
          setEntry(false);
        } else setError(String(e));
      });
    return () => {
      active = false;
    };
  }, [machine, item.id, item.config, attempt, showPrivate, entry]);
  useEffect(() => {
    if (!doc || !holder.current || review) return;
    const lang = doc.path.endsWith(".toml")
      ? StreamLanguage.define(toml)
      : /\.(jsonc?|hook)$/.test(doc.path)
        ? json()
        : markdown();
    const theme = new Compartment();
    const colors = () => (isDark() ? oneDark : []);
    const view = new EditorView({
      parent: holder.current,
      doc: draft,
      extensions: [
        basicSetup,
        lang,
        wrap ? EditorView.lineWrapping : [],
        EditorState.readOnly.of(!doc.editable),
        EditorView.editable.of(doc.editable),
        theme.of(colors()),
        EditorView.updateListener.of((change) => {
          if (change.docChanged) {
            const value = change.state.doc.toString();
            setDraft(
              doc.text.includes("\r\n") ? value.replace(/\n/g, "\r\n") : value,
            );
          }
        }),
      ],
    });
    const observer = new MutationObserver(() =>
      view.dispatch({ effects: theme.reconfigure(colors()) }),
    );
    observer.observe(document.documentElement, {
      attributeFilter: ["data-theme"],
    });
    return () => {
      observer.disconnect();
      view.destroy();
    };
  }, [doc, review, fieldsOpen, wrap]);
  const fieldChanges = Object.keys(changes).length > 0;
  const dirty = fieldChanges || (doc !== undefined && draft !== doc.text);
  async function configure() {
    setBusy(true);
    setError("");
    try {
      const { text } = await call<{ text: string }>(machine, {
        action: "configure",
        id: item.id,
        expected: doc!.revision,
        fields: changes,
      });
      setDraft(text);
      setChanges({});
      setFieldsOpen(false);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }
  useEffect(() => {
    lock(dirty || busy);
    return () => lock(false);
  }, [dirty, busy, lock]);
  const save = async () => {
    setError("");
    setBusy(true);
    try {
      const shared = {
        id: item.id,
        expected: doc!.revision,
        text: draft,
        review: review || null,
      };
      const payload = item.config
        ? { action: "mcpeditconfig", ...shared }
        : { action: "edit", ...shared, entry: !!doc!.entry };
      if (review) done(await call<Snapshot>(machine, payload));
      else setReview((await call<Plan>(machine, payload)).review);
    } catch (e) {
      setError(String(e));
      setReview("");
    } finally {
      setBusy(false);
    }
  };
  const parts = review
    ? diffLines(doc!.text, draft, { timeout: 250, maxEditLength: 3000 })
    : undefined;
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      {error && (
        <p role="alert" className={cn(alert, "mx-4 my-3")}>
          {error}
        </p>
      )}
      {!doc ? (
        error ? (
          <button
            className={cn(outline, "mx-4 self-start")}
            onClick={() => retry((n) => n + 1)}
          >
            Retry
          </button>
        ) : (
          <p className="p-5" role="status">
            Loading file…
          </p>
        )
      ) : (
        <>
          {((scoped && !fileOnly) ||
            (doc.editable && !doc.entry && !!doc.fields?.length)) &&
            !review &&
            !dirty && (
              <div className="m-3 flex flex-wrap items-center gap-2">
                {scoped && !fileOnly && (
                  <div className={seg} role="group" aria-label="Show">
                    <button
                      className={segButton}
                      aria-pressed={entry}
                      onClick={() => setEntry(true)}
                    >
                      This entry
                    </button>
                    <button
                      className={segButton}
                      aria-pressed={!entry}
                      onClick={() => setEntry(false)}
                    >
                      Whole file
                    </button>
                  </div>
                )}
                {doc.editable && !doc.entry && !!doc.fields?.length && (
                  <button
                    className={outline}
                    onClick={() => setFieldsOpen(!fieldsOpen)}
                  >
                    {fieldsOpen ? "Text editor" : "Edit common settings"}
                  </button>
                )}
              </div>
            )}
          {fieldsOpen ? (
            <fieldset
              className="m-0 min-h-0 min-w-0 flex-1 overflow-auto border-0 p-4 wrap-anywhere"
              disabled={busy}
            >
              <SettingsFields
                fields={doc.fields}
                changes={changes}
                change={setChanges}
              />
            </fieldset>
          ) : review ? (
            <div className="min-h-0 flex-1 overflow-auto px-4 py-3">
              {parts?.map((part, i) => (
                <pre
                  key={i}
                  className={cn(
                    "m-0 leading-[1.6] wrap-anywhere whitespace-pre-wrap",
                    part.added && "bg-added-bg text-added",
                    part.removed && "bg-removed-bg text-removed",
                  )}
                >
                  {part.value}
                </pre>
              )) ?? (
                <p>Diff too large. Split your edit into smaller changes.</p>
              )}
            </div>
          ) : (
            <div
              ref={holder}
              style={{ fontSize }}
              className="min-h-0 flex-1 overflow-hidden"
            />
          )}
          <div
            className={cn(
              line,
              "shrink-0 flex-wrap border-t border-line px-4 py-3",
            )}
          >
            <p className="m-0 mr-auto text-xs">
              {item.config && !review && !dirty
                ? "Every connected harness entry starts the server from this config."
                : doc.entry && !doc.editable
                  ? item.kind === "Hook"
                    ? "Read only. Edit hooks in the whole file."
                    : "Read only. This file is managed or protected."
                  : doc.entry && !review && !dirty
                    ? "Saving changes only this entry."
                    : doc.private
                      ? "Read only. This file holds private account details."
                      : !doc.editable
                        ? "Read only. This file is managed or protected."
                        : review
                          ? "Review the highlighted changes before saving."
                          : dirty
                            ? "Unsaved changes"
                            : fieldsOpen
                              ? "No changes"
                              : "Ctrl+F to search"}
            </p>
            <div className="ml-auto flex flex-wrap items-center justify-end gap-1">
              {dirty && (
                <button
                  onClick={() => {
                    setDoc({ ...doc });
                    setChanges({});
                    setError("");
                    setDraft(doc.text);
                    setReview("");
                  }}
                  disabled={busy}
                >
                  Discard draft
                </button>
              )}
              {review && (
                <button onClick={() => setReview("")} disabled={busy}>
                  Back
                </button>
              )}
              {doc.editable && (
                <button
                  className={primary}
                  onClick={fieldsOpen ? configure : save}
                  disabled={!dirty || busy || (!!review && !parts)}
                >
                  {fieldsOpen
                    ? "Preview in editor"
                    : review
                      ? "Save with backup"
                      : "Review changes"}
                </button>
              )}
            </div>
          </div>
        </>
      )}
    </div>
  );
}
