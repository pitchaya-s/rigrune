import type { Entry } from "./catalog";

/** How many percent of the public projects with a technology have something.
 * Without one, it's of all of them. */
export type Share = { share: number; with: string | null };
/** A skill or MCP server that public projects choose. */
export type Choice = Share & {
  name: string;
  about?: string;
  /** The repository of a skill, and its folder there. */
  from?: string;
  path?: string;
  /** The address of a server, or what npx starts. */
  url?: string;
  args?: string[];
};
/** What the library lacks, for a project or for any of them. */
export type Lacking = { absent?: Choice[] };

/** Says how many projects have it, such as "18% of projects with React". */
export function popularity(share: Share) {
  const percent = Math.round(share.share) + "% of";
  return share.with
    ? `${percent} projects with ${share.with}`
    : `${percent} public projects`;
}

/** The most chosen first, with few from the same repository near the top. */
export function varied(choices: Choice[], each = 2) {
  const best = new Map<string, Choice>();
  for (const choice of choices) {
    const key = JSON.stringify([choice.from, choice.name]);
    if (choice.share > (best.get(key)?.share ?? 0)) best.set(key, choice);
  }
  const seen = new Map<string, number>();
  const ranked = [...best.values()]
    .sort((a, b) => b.share - a.share)
    .map((choice) => {
      const n = seen.get(choice.from ?? choice.name) ?? 0;
      seen.set(choice.from ?? choice.name, n + 1);
      return { choice, later: n >= each };
    });
  return [
    ...ranked.filter((r) => !r.later),
    ...ranked.filter((r) => r.later),
  ].map((r) => r.choice);
}

/** What Discover opens and installs. */
export function entryOf(choice: Choice): Entry {
  const { name, about, from, path, url, args } = choice;
  return {
    name,
    description: about,
    repo: from,
    path,
    url,
    setup: args && {
      config: { command: "npx", args: ["-y", ...args] },
      variables: [],
    },
    sources: ["GitHub"],
    reason: `In ${popularity(choice)}`,
    share: popularity(choice).replace(" of projects", ""),
  };
}
