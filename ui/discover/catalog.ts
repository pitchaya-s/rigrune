export type Entry = {
  name: string;
  description?: string;
  repo?: string;
  installs?: number;
  url?: string;
  title?: string;
  sources?: string[];
  topic?: string;
  reason?: string;
  path?: string;
  revision?: string;
};

export function serverName(entry: Entry) {
  const parts = entry.name.split("/");
  const last = parts.at(-1)!;
  return (last === "mcp" && parts.length > 1 ? parts.at(-2)! : last).replace(
    /[^A-Za-z0-9_.-]/g,
    "-",
  );
}
export function publisher(entry: Entry) {
  if (entry.repo) return entry.repo;
  try {
    return new URL(entry.url!).hostname;
  } catch {
    return entry.name.split("/")[0];
  }
}

export function repositoryEntries(
  repo: string,
  revision: string,
  paths: string[],
): Entry[] {
  return paths.map((path) => ({
    repo,
    revision,
    path,
    name: (path === "." ? repo : path).split("/").at(-1)!,
    description: path === "." ? "Repository root" : path,
  }));
}

export function similarSkills(entry: Entry, matches: Entry[], limit: number) {
  const terms = (e: Entry) =>
    new Set(
      e.name
        .toLowerCase()
        .split(/[^a-z0-9]+/)
        .filter(
          (word) =>
            word.length > 1 &&
            !["skill", "skills", "agent", "agents"].includes(word),
        ),
    );
  const keywords = terms(entry);
  return matches
    .filter((item) => item.repo && item.repo !== entry.repo)
    .map((item) => ({
      item,
      score:
        Number(!!entry.topic && entry.topic === item.topic) +
        [...terms(item)].filter((word) => keywords.has(word)).length,
    }))
    .filter(({ score }) => score > 0)
    .sort((a, b) => b.score - a.score)
    .slice(0, limit)
    .map(({ item }) => item);
}

// Interleave pages so smaller directories also appear near the top. The
// same published skill can be indexed by name alone or by GitHub folder.
export function mergeResults(previous: Entry[], pages: Entry[][]) {
  const found = new Map<string, Entry>();
  function add(entry: Entry) {
    const key = JSON.stringify([
      entry.repo?.toLowerCase(),
      entry.name,
      entry.url,
    ]);
    const old = found.get(key);
    if (!old) {
      found.set(key, entry);
      return;
    }
    found.set(key, {
      ...old,
      path: old.path ?? entry.path,
      description: old.description || entry.description,
      installs: old.installs ?? entry.installs,
      sources: [...new Set([...(old.sources ?? []), ...(entry.sources ?? [])])],
    });
  }
  previous.forEach(add);
  const length = Math.max(0, ...pages.map((page) => page.length));
  for (let i = 0; i < length; i++)
    for (const page of pages) if (page[i]) add(page[i]);
  return [...found.values()];
}
