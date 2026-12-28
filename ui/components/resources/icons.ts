import { entries, names } from "../../../scripts/icon-library.mjs";
import type { Catalog, Resource } from "../../lib/types";

import { aliases, familiarBrands, topics } from "./iconTopics.ts";
type Icon = {
  color: boolean;
  id: string;
  label: string;
  source: (typeof entries)[number][0];
  index: number;
};

const defaults: Record<Resource["kind"], string> = {
  Skill: "skill",
  MCP: "server",
  Agent: "agent",
  Instructions: "instructions",
  Command: "command",
  Rule: "rule",
  Settings: "settings",
  Hook: "hooks",
  Plugins: "plugins",
};
const reserved = new Set(topics.map(([id]) => id));
const byId = new Map<string, Icon>();
const brands = new Map<string, Icon>();
const keywords = new Map<string, Icon>();
const symbols = new Map<string, Icon>();
const titles = new Set<string>();
const key = (s: string) =>
  s
    .toLowerCase()
    .normalize("NFKD")
    .replace(/[^\p{L}0-9]/gu, "");
const rules = new Map(topics.map((row) => [row[1], row]));
// Preserve existing overrides when libraries share a brand name.
const legacy: Record<string, string> = {
  "simple:hermes": "simple:hermes",
  "lobe:hermesagent": "hermes",
  "simple:githubcopilot": "copilot",
  "lobe:copilot": "lobe:copilot",
};
export const icons: Icon[] = entries.map(([source, slug, title], index) => {
  const symbol = source === "Lucide";
  const rule = symbol ? rules.get(slug) : undefined;
  const qualified = (source === "Lobe" ? "lobe:" : "simple:") + slug;
  const id = symbol
    ? (rule?.[0] ?? "lucide:" + slug)
    : (legacy[qualified] ??
      (byId.has(slug) || reserved.has(slug) ? qualified : slug));
  const label = titles.has(title.toLowerCase())
    ? title + " (" + source + ")"
    : title;
  titles.add(title.toLowerCase());
  const icon: Icon = {
    id,
    index,
    label,
    source,
    color: source === "Lobe" && slug.endsWith("-color"),
  };
  byId.set(id, icon);
  // The command line takes the names from lucide.dev.
  if (symbol) byId.set("lucide:" + slug, icon);
  // Only a plain mark can win automatic matching. Color and text variants
  // remain available as explicit choices.
  if (source === "Lobe" && slug.includes("-")) return icon;
  const target = symbol ? symbols : brands;
  for (const term of [key(slug), key(title)])
    if (term && !target.has(term)) target.set(term, icon);
  return icon;
});
// A saved icon keeps working after Lucide renames it.
for (const [name, slug] of names) {
  const icon = byId.get("lucide:" + slug);
  if (icon && !byId.has("lucide:" + name)) byId.set("lucide:" + name, icon);
}

for (const [id, slug, words] of topics) {
  const icon = byId.get(id);
  if (!icon) throw new Error("Missing Lucide icon " + slug);
  for (const word of [id, ...words.split(" ")]) keywords.set(key(word), icon);
}
for (const [alias, id] of Object.entries(aliases)) {
  const icon = byId.get(id);
  if (icon) brands.set(alias, icon);
}
byId.set("playwright", byId.get("testing")!);

export function iconById(id: string) {
  return byId.get(id);
}

const popular =
  "react github docker rust figma typescript python claude openai gemini codex testing security database layout design docs api workflow code cloud writing search"
    .split(" ")
    .map((id) => byId.get(id)!);
const ordered = [...new Set([...popular, ...keywords.values(), ...icons])];
const searchable = icons.map(
  (icon) =>
    key(icon.label) + " " + key(icon.id) + " " + key(entries[icon.index][1]),
);
for (const [term, icon] of [...keywords, ...brands]) {
  searchable[icon.index] += " " + term;
}
for (const [name] of names) {
  const icon = byId.get("lucide:" + name);
  if (icon) searchable[icon.index] += " " + key(name);
}
export function searchIcons(query: string) {
  const term = key(
    query.replace(/c\+\+/gi, "cplusplus").replace(/c#/gi, "csharp"),
  );
  if (!term) return ordered;
  const best = brands.get(term) ?? keywords.get(term) ?? symbols.get(term);
  const results = ordered.filter(
    (icon) => icon !== best && searchable[icon.index].includes(term),
  );
  return best ? [best, ...results] : results;
}

// These terms also occur as brand names. Keep e.g. "security-scan"
// and "sync-files" focused on the operation.
const common = new Set(
  "agentskills automatic element files first framework here icon just known less line local loop magic make near note readme scan shell slides smart sync target task tool".split(
    " ",
  ),
);
const shortBrands = new Set(
  "gh go js ts py rs tf hf git css aws gcp gpt vue php npm bun ios lua vim zig k8s n8n pip rss svg xml mdx pi amp uv s3 eks gke tsc mac".split(
    " ",
  ),
);
const generic = new Set([
  "skill",
  "agent",
  "server",
  "code",
  "api",
  "plugins",
  "instructions",
  "rule",
  "settings",
  "command",
  "hooks",
  "web",
  "data",
  "build",
  "browser",
]);
const brandedTerms = new Set(
  "markdown html5 css pytest gmail ffmpeg latex json csharp".split(" "),
);

function tokenize(input: string) {
  return input
    .replace(/(?:https?:\/\/)?(?:www\.)?(?:github|gitlab)\.com\//gi, " ")
    .replace(/\bc\+\+/gi, "cplusplus")
    .replace(/\bc#/gi, "csharp")
    .replace(/\.net\b/gi, "dotnet")
    .replace(/([A-Z]+)([A-Z][a-z])/g, "$1 $2")
    .replace(/([a-z])([A-Z])/g, "$1 $2")
    .split(/[^\p{L}0-9]+/u)
    .filter(Boolean);
}
type Mode = "name" | "source" | "prose";
const found = new Map<string, Icon | undefined>();
function match(input: string, mode: Mode = "name") {
  if (!input) return undefined;
  const key = mode + input;
  if (!found.has(key)) found.set(key, search(input, mode));
  return found.get(key);
}
function search(input: string, mode: Mode) {
  const tokens = tokenize(input).slice(0, mode === "prose" ? 64 : 24);
  const words = tokens.map((word) => word.toLowerCase());
  let topic: Icon | undefined;
  let fallback: Icon | undefined;
  let symbol: Icon | undefined;
  // Longest phrase first so "GitHub Actions" wins over "GitHub".
  for (let i = 0; i < words.length; i++) {
    for (let n = Math.min(4, words.length - i); n > 0; n--) {
      const term = words.slice(i, i + n).join("");
      const brand = brands.get(term);
      const hint = keywords.get(term);
      if (
        brand &&
        (term.length >= 4 || shortBrands.has(term) || words.length === 1) &&
        !common.has(term) &&
        (!hint || brandedTerms.has(term)) &&
        !(term === "go" && words[i + 1] === "to")
      ) {
        // Prose is noisy. Accept proper names and familiar technology names.
        if (
          mode !== "prose" ||
          /[A-Z]/.test(tokens[i]) ||
          familiarBrands.has(brand.id) ||
          aliases[term] ||
          popular.includes(brand)
        )
          return brand;
      }
      if (mode === "source") continue;
      if (hint) {
        if (generic.has(hint.id)) fallback ??= hint;
        else topic ??= hint;
      }
      if (mode === "name" && !common.has(term) && term.length >= 4)
        symbol ??= symbols.get(term);
    }
  }
  return topic ?? symbol ?? fallback;
}
type Input = Pick<Resource, "name" | "kind"> &
  Partial<Pick<Resource, "description" | "id" | "path">> & {
    title?: string;
    repo?: string;
    publisher?: string;
  };

/** Where the folder that this is in came from. */
function originOf(path: string, catalog?: Catalog) {
  const origins = catalog?.origins ?? {};
  for (let at = path.length; at > 0; at = path.lastIndexOf("/", at - 1)) {
    const origin = origins[path.slice(0, at)];
    if (origin && at < path.length) return origin;
  }
}

export function resolveIcon(item: Input, catalog?: Catalog, automatic = false) {
  const meta = item.id ? catalog?.labels[item.id] : undefined;
  const manual = meta?.icon && byId.get(meta.icon);
  if (!automatic && manual) return manual;
  const fallback = byId.get(defaults[item.kind])!;
  // A harness file's extension is a storage format, not its subject.
  const name = item.name.replace(/\.(jsonc?|toml|ya?ml|md)$/i, "");
  if (item.kind === "Instructions" && /^agents$/i.test(name)) return fallback;
  const named = match(name);
  if (named && !generic.has(named.id)) return named;
  const title = item.title ? match(item.title) : undefined;
  if (title && !generic.has(title.id)) return title;
  const tags = meta?.tags && match(meta.tags.join(" "));
  if (tags) return tags;
  const path = item.path;
  const origin = item.repo ?? (path && originOf(path, catalog));
  const parts =
    origin
      ?.replace(/@[a-z0-9._-]+$/i, "")
      .replace(/\.git$/, "")
      .split("/") ?? [];
  const repo = match(parts.at(-1) ?? "", "source");
  if (repo) return repo;
  // Only skill descriptions are supplied by the author in local inventories.
  const description =
    (item.kind === "Skill" || (item.kind === "MCP" && !item.id)) &&
    item.description
      ? match(item.description, "prose")
      : undefined;
  const publisher = match(parts.at(-2) ?? item.publisher ?? "", "source");
  if (
    description &&
    (!named || description.source !== "Lucide") &&
    !generic.has(description.id)
  )
    return description;
  if (publisher && (!named || named.id === "skill" || named.id === "agent"))
    return publisher;
  if (item.kind === "Settings") return fallback;
  return named ?? title ?? description ?? fallback;
}
