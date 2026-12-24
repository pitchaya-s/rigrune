import { useEffect, useEffectEvent, useState } from "react";

export type ServerDraft = {
  name: string;
  config: {
    url?: string;
    /** Keys stay in environment variables. `${}` still needs a name. */
    headers?: Record<string, string>;
    command?: string;
    args?: string[];
    env?: Record<string, string>;
    cwd?: string;
  };
  notes: string[];
  /** The package it starts, when no version is fixed. */
  newest?: string;
  skip?: boolean;
};

/** Reads pasted text into servers shortly after each change. */
export function useServers(
  request: <T>(payload: object) => Promise<T>,
  initial = "",
  /** Adds what the text doesn't say. */
  complete = (server: ServerDraft) => server,
) {
  const [text, setText] = useState(initial);
  const completed = useEffectEvent(complete);
  const [servers, setServers] = useState<ServerDraft[]>([]);
  const [problem, setProblem] = useState("");
  useEffect(() => {
    let current = true;
    const timer = window.setTimeout(async () => {
      let next: ServerDraft[] = [];
      let failed = "";
      if (text.trim())
        try {
          next = (
            await request<{ servers: ServerDraft[] }>({
              action: "mcpread",
              text,
            })
          ).servers;
        } catch (e) {
          failed = String(e).replace(/^(Error: )+/, "");
        }
      if (!current) return;
      const read = next.map((server) => completed(server));
      // Keep the values someone filled in before they changed the text.
      setServers((prev) =>
        read.map((server, i) => {
          const filled = prev[i]?.config;
          const keep = (
            key: "env" | "headers",
            blank: (value: string) => boolean,
          ) =>
            server.config[key] && {
              [key]: Object.fromEntries(
                Object.entries(server.config[key]).map(([name, value]) => [
                  name,
                  blank(value) ? (filled?.[key]?.[name] ?? value) : value,
                ]),
              ),
            };
          return {
            ...server,
            config: {
              ...server.config,
              ...keep("env", (value) => !value),
              ...keep("headers", (value) => value.endsWith("${}")),
            },
          };
        }),
      );
      setProblem(failed);
    }, 300);
    return () => {
      current = false;
      window.clearTimeout(timer);
    };
  }, [text, request]);
  const edit = (i: number, change: Partial<ServerDraft>) =>
    setServers((prev) =>
      prev.map((server, j) => (j === i ? { ...server, ...change } : server)),
    );
  return { text, setText, servers, edit, problem };
}
