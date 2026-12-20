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
import { alert, cn, line, outline, primary } from "../components/ui";

type Document = {
  fields: Setting[];
  path: string;
  revision: string;
  text: string;
  editable: boolean;
};
type Props = {
  machine: Machine;
  item: Pick<Resource, "id" | "name" | "kind" | "path">;
  done: (snapshot: Snapshot) => void;
  lock: (dirty: boolean) => void;
};
export default function Editor({ machine, item, done, lock }: Props) {
  const {
    wrap: [wrap],
    fontSize: [fontSize],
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
  useEffect(() => {
    let active = true;
    setError("");
    call<Document>(machine, { action: "inspect", id: item.id })
      .then((data) => {
        if (!active) return;
        setDoc(data);
        setDraft(data.text);
      })
      .catch((e) => {
        if (active) setError(String(e));
      });
    return () => {
      active = false;
    };
  }, [machine, item.id, attempt]);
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
      const payload = {
        action: "edit",
        id: item.id,
        expected: doc!.revision,
        text: draft,
        review: review || null,
      };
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
          {doc.editable && !!doc.fields?.length && !review && !dirty && (
            <button
              className={cn(outline, "m-3 self-start")}
              onClick={() => setFieldsOpen(!fieldsOpen)}
            >
              {fieldsOpen ? "Text editor" : "Edit common settings"}
            </button>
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
              {!doc.editable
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
