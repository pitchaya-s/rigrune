import { useEffect, useState } from "react";

export type ServerDraft = {
  name: string;
  config: {
    url?: string;
    command?: string;
    args?: string[];
    env?: Record<string, string>;
    cwd?: string;
  };
  notes: string[];
  skip?: boolean;
};

/** Reads pasted text into servers shortly after each change. */
export function useServers(request: <T>(payload: object) => Promise<T>) {
  const [text, setText] = useState("");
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
      setServers(next);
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
