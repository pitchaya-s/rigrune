import { useEffect, useEffectEvent, useState } from "react";

export type ServerDraft = {
  name: string;
  config: {
    url?: string;
    headers?: Record<string, string>;
    command?: string;
    args?: string[];
    env?: Record<string, string>;
    cwd?: string;
  };
  notes: string[];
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
          const filled = prev[i]?.config.env;
          const env = Object.entries(server.config.env ?? {});
          if (!filled || !env.length) return server;
          return {
            ...server,
            config: {
              ...server.config,
              env: Object.fromEntries(
                env.map(([key, value]) => [key, value || (filled[key] ?? "")]),
              ),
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
