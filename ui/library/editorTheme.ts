import { HighlightStyle, syntaxHighlighting } from "@codemirror/language";
import { EditorView } from "@codemirror/view";
import { tags as t } from "@lezer/highlight";

// The app's own colours, so a file looks like part of the page around it and
// follows the theme and accent. Keys, text and values each get one colour.
const surfaces = EditorView.theme({
  "&": { color: "var(--ink)", backgroundColor: "var(--surface)" },
  "&.cm-focused": { outline: "none" },
  ".cm-content": { caretColor: "var(--ink)" },
  ".cm-cursor, .cm-dropCursor": { borderLeftColor: "var(--ink)" },
  "&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground, .cm-content ::selection":
    {
      backgroundColor: "color-mix(in srgb, var(--focus) 28%, transparent)",
    },
  ".cm-gutters": {
    backgroundColor: "var(--surface)",
    color: "color-mix(in srgb, var(--muted) 70%, var(--surface))",
    border: "none",
  },
  ".cm-activeLine": {
    backgroundColor: "color-mix(in srgb, var(--bg) 55%, transparent)",
  },
  ".cm-activeLineGutter": {
    backgroundColor: "color-mix(in srgb, var(--bg) 55%, transparent)",
    color: "var(--ink)",
  },
  ".cm-selectionMatch": {
    backgroundColor: "color-mix(in srgb, var(--focus) 16%, transparent)",
  },
  ".cm-searchMatch": {
    backgroundColor: "var(--warn-bg)",
    outline: "1px solid color-mix(in srgb, var(--warn) 45%, transparent)",
  },
  ".cm-searchMatch.cm-searchMatch-selected": {
    backgroundColor: "color-mix(in srgb, var(--warn) 32%, var(--warn-bg))",
  },
  ".cm-panels": {
    backgroundColor: "var(--bg)",
    color: "var(--ink)",
    fontFamily: '"Red Hat Text Variable", sans-serif',
  },
  ".cm-panels.cm-panels-top": { borderBottom: "1px solid var(--line)" },
  ".cm-panels.cm-panels-bottom": { borderTop: "1px solid var(--line)" },
  ".cm-foldPlaceholder": {
    backgroundColor: "var(--bg)",
    border: "none",
    color: "var(--muted)",
  },
  ".cm-tooltip": {
    border: "1px solid var(--line)",
    backgroundColor: "var(--surface)",
  },
});

const syntax = HighlightStyle.define([
  { tag: [t.propertyName, t.keyword], color: "var(--purple)" },
  { tag: [t.string, t.monospace], color: "var(--file)" },
  { tag: [t.number, t.bool, t.null, t.atom], color: "var(--skill)" },
  {
    tag: [t.comment, t.meta, t.processingInstruction, t.separator, t.quote],
    color: "var(--muted)",
  },
  { tag: t.heading, fontWeight: "600" },
  { tag: t.strong, fontWeight: "600" },
  { tag: t.emphasis, fontStyle: "italic" },
  { tag: t.strikethrough, textDecoration: "line-through" },
  { tag: [t.link, t.url], color: "var(--purple)" },
  { tag: t.invalid, color: "var(--danger)" },
]);

export const editorTheme = [surfaces, syntaxHighlighting(syntax)];
