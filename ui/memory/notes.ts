/** A note that Claude Code keeps, one Markdown file. */
export type Note = {
  file: string;
  name: string;
  title: string;
  about: string;
  type: string | null;
  text: string;
  revision: string;
  changed: number | null;
  /** The note as a section for an instruction file. */
  instruction: string;
  /** Whether Claude Code reads its line in the index, never gets that far, or
   * has no line for it. */
  listed: "read" | "cut" | "missing";
};
type Index = {
  file: string;
  text: string;
  revision: string;
  lines: number;
  /** How many of its lines are read, when that isn't all of them. */
  read: number | null;
};
/** The notes of one project. */
export type Folder = {
  path: string;
  name: string;
  project: string | null;
  gone: boolean;
  index: Index | null;
  notes: Note[];
};
export type Host = { harness: string; ready: boolean; file: string | null };
export type Memory = {
  projects: Folder[];
  problems: string[];
  /** Claude Code's settings turn its memory off. */
  off: boolean;
  harnesses: Host[];
};
export type Row = { note: Note; folder: Folder; name: string };

export const listNotes = { action: "memory", operation: "list" };
export const deleteNote = (file: string) => ({
  action: "memory" as const,
  operation: "delete" as const,
  files: [file],
});
export const relist = (file: string) => ({
  action: "memory" as const,
  operation: "relist" as const,
  file,
});
export const promote = (wanted: {
  file: string;
  text: string;
  harnesses: string[];
  project: boolean;
  remove: boolean;
}) => ({
  action: "memory" as const,
  operation: "promote" as const,
  ...wanted,
});

/** Claude Code's own names for the types, and what each one is for. */
export const types: Record<string, string> = {
  user: "About you",
  feedback: "Feedback",
  project: "Project",
  reference: "Reference",
};
export const typeName = (type: string | null) =>
  type ? (types[type] ?? type) : "";

export const matches = ({ note, folder }: Row, words: string[]) => {
  const text = [note.title, note.name, folder.name, note.text]
    .join("\n")
    .toLowerCase();
  return words.every((word) => text.includes(word));
};
