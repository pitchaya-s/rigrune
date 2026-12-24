/** A session of any harness, as the list has it. */
export type Session = {
  harness: string;
  id: string;
  title: string;
  cwd: string;
  started: string;
  updated: string;
  count: number;
  /** The message that fits the search best, and a part of it. */
  message?: number;
  excerpt?: string;
};
export type Found = {
  /** Session search is turned off on that machine. */
  off?: boolean;
  /** How many are in the logs, and how many of them match. */
  all: number;
  total: number;
  /** How many still have to be read. */
  left: number;
  sessions: Session[];
  projects: { path: string; name: string; count: number }[];
};
export type Message = { mine: boolean; time: string; text: string };
export type Whole = Session & {
  messages: Message[];
  /** The command that opens it again. */
  command?: string;
  /** Its folder doesn't exist any more. */
  gone: boolean;
};

export const listSessions = (wanted: {
  query: string;
  harnesses: string[];
  project: string | null;
  limit: number;
}) => ({
  action: "sessions" as const,
  operation: "list" as const,
  ...wanted,
});
const one = (operation: string) => (session: Session) => ({
  action: "sessions" as const,
  operation,
  harness: session.harness,
  id: session.id,
});
export const readSession = one("read");
export const resumeSession = one("resume");

export const keyOf = (session: Session) => session.harness + " " + session.id;
export const folderOf = (path: string) =>
  path.replace(/\/+$/, "").split("/").pop() || path;
export const wordsOf = (query: string) =>
  query.toLowerCase().split(/\s+/).filter(Boolean);
export const has = (text: string, words: string[]) => {
  const low = text.toLowerCase();
  return words.length > 0 && words.every((word) => low.includes(word));
};
