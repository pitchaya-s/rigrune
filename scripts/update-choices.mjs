// Refresh what people choose for the technologies of their projects.
//
// Public repositories list their skills in skills-lock.json, which npx skills
// writes, and their MCP servers in .mcp.json. This counts which of them go with
// which technologies, and RigRune suggests from that.
//
//   cargo build --release
//   node scripts/update-choices.mjs FOLDER [--minutes 15] [--output FILE]
//
// A public project has the same chance as any other to be counted: this takes
// random moments of the past month, and looks at every project that was last
// changed at one of them. About one in 170 lists its skills. Each person has
// one vote for a technology, however many projects they have.
//
// FOLDER keeps what was found, without the names of projects and people, so
// that every run adds to the last ones. .github/workflows/choices.yml runs this
// every night. Nothing from a repository is run.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  realpathSync,
  rmSync,
  truncateSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

const OWN = fileURLToPath(
  new URL("../src/stack/choices.json", import.meta.url),
);
const RIGRUNE = resolve("target/release/rigrune");
const { positionals, values: options } = parseArgs({
  allowPositionals: true,
  options: {
    minutes: { type: "string", default: "15" },
    output: { type: "string", default: OWN },
  },
});
/** Nobody reads the result before people get it. */
const unread = resolve(options.output) !== OWN;
/** Days after which a project says too little about what people use now. */
const KEEP = 90;
/** Whoever installs more than this didn't choose them for the project. */
const BULK = 40;
/** The people who have to choose something. With fewer, the share says more
 * about them than about the technology. */
const PEOPLE = 10;
/** With fewer who list skills, and servers, there is no new table. */
const ENOUGH = [6000, 1500];
/** The part of the requests to leave for tools that sign in as the same one. */
const RESERVE = 0.2;
const DAY = 24 * 60 * 60 * 1000;

const [folder] = positionals;
if (!folder) throw new Error("Say which folder keeps what was found.");
mkdirSync(folder, { recursive: true });
const token =
  process.env.GH_TOKEN ??
  execFileSync("gh", ["auth", "token"], { encoding: "utf8" });
const sleep = (seconds) => new Promise((r) => setTimeout(r, seconds * 1000));

/** When GitHub wants no requests until then, none of them goes out. */
let quiet = 0;

/** Nothing when it isn't there, or doesn't come after a few times. */
async function github(path, body) {
  for (let attempt = 0; attempt < 4; attempt++) {
    while (quiet > Date.now()) await sleep((quiet - Date.now()) / 1000);
    const answer = await fetch("https://api.github.com" + path, {
      method: body ? "POST" : "GET",
      body: body && JSON.stringify(body),
      headers: {
        authorization: "Bearer " + token.trim(),
        "user-agent": "rigrune-choices",
      },
      signal: AbortSignal.timeout(60_000),
    }).catch(() => undefined);
    const header = (name) => Number(answer?.headers.get(name) ?? 0);
    const reset = header("x-ratelimit-reset") - Date.now() / 1000 + 2;
    const found = await answer?.json().catch(() => undefined);
    // GraphQL says that it had enough in an answer that looks fine.
    const enough = found?.errors?.some((e) => /limit/i.test(e.type ?? ""));
    if (answer?.ok && found && !enough && (found.data || !found.errors)) {
      const least = header("x-ratelimit-limit") * RESERVE;
      if (header("x-ratelimit-remaining") < least)
        quiet = Math.max(quiet, Date.now() + reset * 1000);
      return found;
    }
    if ([404, 409, 422, 451].includes(answer?.status)) return;
    const limited = enough || /rate limit/i.test(found?.message ?? "");
    if (answer?.status === 403 && !limited) return;
    const spent = limited && header("x-ratelimit-remaining") === 0;
    const wait = header("retry-after") || (limited ? 120 : 5 * (attempt + 1));
    if (limited) console.log(`Waiting: ${found.message ?? "limit reached"}`);
    const until = Date.now() + (spent ? Math.max(reset, wait) : wait) * 1000;
    if (limited) quiet = Math.max(quiet, until);
    else await sleep(wait);
  }
}

async function inParallel(items, width, work) {
  const rest = [...items.entries()];
  const results = [];
  const next = async () => {
    for (let one; (one = rest.shift());)
      results[one[0]] = await work(one[1], one[0]);
  };
  await Promise.all(Array.from({ length: width }, next));
  return results;
}
const batches = (all, size) =>
  Array.from({ length: Math.ceil(all.length / size) }, (_, i) =>
    all.slice(i * size, (i + 1) * size),
  );

const BORN = "... on User{createdAt} ... on Organization{createdAt}";

/** Every project that was last changed in the same few seconds, and which of
 * them have a list. */
async function moment() {
  const at = Date.now() - 60_000 - Math.random() * 30 * DAY;
  const time = (ms) => new Date(ms).toISOString().slice(0, 19) + "Z";
  const query = `is:public pushed:${time(at)}..${time(at + 9000)}`;
  const found = { looked: 0, with: [] };
  for (let after = null; ;) {
    const answer = await github("/graphql", {
      query: `query($query:String!,$after:String){search(type:REPOSITORY,first:100,query:$query,after:$after){
        pageInfo{hasNextPage endCursor}
        nodes{...on Repository{nameWithOwner owner{${BORN}}
          skills:object(expression:"HEAD:skills-lock.json"){id}
          servers:object(expression:"HEAD:.mcp.json"){id}}}}}`,
      variables: { query, after },
    });
    const page = answer?.data?.search;
    if (!page) return found;
    const there = page.nodes.filter(Boolean);
    found.looked += there.length;
    for (const one of there)
      if (one.skills || one.servers)
        found.with.push({
          repo: one.nameWithOwner,
          born: one.owner?.createdAt ?? "",
        });
    if (!page.pageInfo.hasNextPage) return found;
    after = page.pageInfo.endCursor;
  }
}

const OTHERS =
  /(^|\/)(node_modules|target|dist|build|out|vendor|third_party|venv|env|site|site-packages|__pycache__|coverage|pods|obj|deriveddata|\.(?!github\/)[^/]*)\//i;
const LISTS = new Set(
  "package.json cargo.toml pyproject.toml go.mod gemfile composer.json pubspec.yaml build.gradle build.gradle.kts pom.xml libs.versions.toml mix.exs directory.packages.props".split(
    " ",
  ),
);
/** Whether RigRune reads a file to see what a project uses. */
function listsPackages(path) {
  const name = path.split("/").at(-1).toLowerCase();
  return (
    LISTS.has(name) ||
    /^requirements.*\.(txt|in)$|\.(csproj|fsproj|tf|dockerfile)$|^dockerfile|^(docker-)?compose.*\.ya?ml$/.test(
      name,
    ) ||
    /^\.github\/workflows\/[^/]+\.ya?ml$/i.test(path)
  );
}

/** Whether a folder can have a file by this name here. */
const plain = (path) =>
  path
    .split("/")
    .every((part) => Buffer.byteLength(part) < 200 && !/^\.{0,2}$/.test(part));
const depth = (path) => path.split("/").length;
async function files({ repo, born }) {
  const tree = await github(`/repos/${repo}/git/trees/HEAD?recursive=1`);
  if (!tree) return;
  const all = tree.tree
    .filter((e) => e.type === "blob" && depth(e.path) <= 7)
    .filter((e) => !OTHERS.test(e.path) && plain(e.path))
    .map((e) => [e.path, e.size ?? 0]);
  const read = all
    .filter(([path, size]) => listsPackages(path) && size < 200_000)
    .map(([path]) => path)
    .sort((a, b) => depth(a) - depth(b) || (a < b ? -1 : 1))
    .slice(0, 14);
  return { repo, born, files: all.slice(0, 6000), read };
}

const parsed = (text) => {
  try {
    return JSON.parse(text);
  } catch {
    return undefined;
  }
};

/** Where a skill is from: `owner/name`, or the site that has it. */
function home(source) {
  const plain = source
    .toLowerCase()
    .replace(/^(https?:\/\/|git@)(www\.)?/, "")
    .replace(/^github\.com[/:]/, "")
    .replace(/\.git$/, "");
  return plain.split("/").slice(0, 2).join("/");
}

const short = (text) => {
  const line = text.replace(/\s+/g, " ").trim();
  if (line.length <= 180) return line;
  const cut = line.slice(0, 180);
  const end = Math.max(cut.lastIndexOf(". "), cut.lastIndexOf("; "));
  return end > 60 ? cut.slice(0, end + 1) : cut.replace(/\s+\S*$/, "") + "…";
};

/** The description at the top of a SKILL.md. */
function description(text) {
  const top = /^---\r?\n([\s\S]*?)\r?\n---/.exec(text)?.[1] ?? "";
  const found = /^description:[ \t]*(.*(?:\r?\n[ \t]+.*)*)/m.exec(top)?.[1];
  const plain = found?.replace(/^[>|][-+]?\s*/, "").trim() ?? "";
  return short(
    /^"/.test(plain)
      ? (parsed(plain.replace(/\s*\n\s*/g, " ")) ?? plain.slice(1, -1))
      : plain.replace(/^'([\s\S]*)'$/, (_, inner) => inner.replace(/''/g, "'")),
  );
}

/** The skills a project asks for, with where each is from. */
function skills(text) {
  const all = Object.entries(parsed(text)?.skills ?? {});
  const said = (value) => (typeof value === "string" ? value : "");
  const plain = ({ name, from }) =>
    /^[\w.:@/ -]{1,80}$/.test(name) && /^[\w.:@/-]{0,120}$/.test(from);
  return all
    .map(([name, skill]) => ({
      name,
      from: home(said(skill?.source)),
      path: said(skill?.skillPath),
    }))
    .filter(plain);
}

/** What the servers of a project are. What could be a key stays out: some
 * people commit one. */
function servers(text) {
  const all = Object.entries(parsed(text)?.mcpServers ?? {});
  return all.flatMap(([name, server]) => {
    const { command, args, env, headers } = server ?? {};
    const url = typeof server?.url === "string" ? server.url : undefined;
    const words = Array.isArray(args)
      ? args.filter((word) => typeof word === "string")
      : [];
    if (!url && typeof command !== "string") return [];
    const is = identity({ url, command, args: words });
    // Nobody else can have it, and the project still counts.
    if (!is) return [{ is: "" }];
    // One that needs a setting is better set up from its own page.
    const plain = !Object.keys({ ...env, ...headers }).length;
    return [{ name, is, plain, ...start({ url, command, args: words }, is) }];
  });
}

/** How to start a server, when that has nothing in it that could be a key. */
function start({ url, command, args }, is) {
  const word = /^(v?\d|-{0,2}[a-z]+([-_.][a-z]+)*)$/;
  if (url) {
    const plain = url.replace(/[?#].*/, "");
    const path = plain.split("/").slice(3).filter(Boolean);
    const fits = /^https:/.test(plain) && path.every((part) => word.test(part));
    return fits ? { url: plain } : {};
  }
  const npm = /(^|\/)(npx|bunx|pnpx)$/;
  if (!npm.test(command) && !args.some((arg) => npm.test(arg))) return {};
  const at = args.findIndex(
    (a) => identity({ command: "npx", args: [a] }) === is,
  );
  const rest = args.slice(at + 1);
  return at >= 0 && rest.every((arg) => arg.length < 25 && word.test(arg))
    ? { args: args.slice(at) }
    : {};
}

/** Reads the lists and what the package files say, for several at once. */
async function read(batch) {
  const blob = (path) =>
    `object(expression:${JSON.stringify("HEAD:" + path)}){...on Blob{text}}`;
  const parts = batch.map(({ repo, read }, i) => {
    const [owner, name] = repo.split("/").map((s) => JSON.stringify(s));
    const texts = ["skills-lock.json", ".mcp.json", ...read];
    return `r${i}:repository(owner:${owner},name:${name}){${texts
      .map((path, j) => `t${j}:${blob(path)}`)
      .join(" ")}}`;
  });
  const answer = await github("/graphql", { query: `{${parts.join(" ")}}` });
  return batch.flatMap(({ repo, born, files, read }, i) => {
    const found = answer?.data?.[`r${i}`];
    if (!found) return [];
    const text = (j) => found[`t${j}`]?.text ?? "";
    const texts = read.map((path, j) => [path, text(j + 2)]);
    try {
      return [
        {
          repo,
          born,
          files,
          skills: skills(text(0)),
          servers: servers(text(1)),
          texts: Object.fromEntries(texts.filter(([, t]) => t)),
        },
      ];
    } catch (error) {
      // One strange file shouldn't stop the count.
      console.log(error.message);
      return [];
    }
  });
}

/** The technologies that RigRune finds, from folders with the package files and
 * empty files of the same sizes. */
function technologies(all) {
  const home = mkdtempSync(join(realpathSync(tmpdir()), "choices-home-"));
  const settings = join(home, ".local/share/rigrune");
  mkdirSync(settings, { recursive: true });
  writeFileSync(
    join(settings, "preferences.json"),
    JSON.stringify({ "suggestions:update": false }),
  );
  const found = new Map();
  for (let at = 0; at < all.length; at += 100) {
    const some = all.slice(at, at + 100);
    const root = join(home, "projects");
    const lay = (project, i) => {
      const place = (path) => {
        const full = join(root, String(i), path);
        mkdirSync(dirname(full), { recursive: true });
        return full;
      };
      place("x");
      const code = new Map();
      const seen = new Set();
      for (const [path, size] of project.files.filter(([p]) => plain(p))) {
        const name = path.split("/").at(-1);
        const ending = name.includes(".") ? name.split(".").at(-1) : "";
        code.set(ending, (code.get(ending) ?? 0) + Math.min(size, 100_000));
        // One of each name says as much as all of them.
        if (!seen.has(name) && !project.texts[path] && seen.size < 1500)
          writeFileSync(place(path), "");
        seen.add(name);
      }
      for (const [path, text] of Object.entries(project.texts))
        writeFileSync(place(path), text);
      for (const [ending, size] of code) {
        if (!ending || ending.length > 12) continue;
        for (let n = 0; n * 100_000 < size && n < 60; n++) {
          const file = place(`src/${n}-size.${ending}`);
          writeFileSync(file, "");
          truncateSync(file, Math.min(100_000, size - n * 100_000));
        }
      }
    };
    for (const [i, project] of some.entries())
      try {
        lay(project, i);
      } catch (error) {
        // Some names can't be on this computer. The rest says enough.
        console.log(error.code ?? error.message);
      }
    const folders = some.map((_, i) => join(root, String(i)));
    const answer = execFileSync(RIGRUNE, ["request"], {
      input: JSON.stringify({ action: "suggest", folders }),
      env: { HOME: home, PATH: process.env.PATH },
      maxBuffer: 1e9,
    });
    parsed(answer).projects.forEach((p, i) =>
      found.set(some[i].repo, p.technologies),
    );
    rmSync(root, { recursive: true });
  }
  rmSync(home, { recursive: true });
  return found;
}

/** What names a server wherever it's written: its package, or its host. */
function identity({ url, command, args = [] }) {
  const link = url ?? args.find((arg) => /^https?:\/\//.test(arg));
  if (link) {
    const at = URL.canParse(link) ? new URL(link) : undefined;
    const here = /^(localhost|\d|\[|.*\.(local|internal)$)/;
    return at && !here.test(at.hostname) ? at.hostname : undefined;
  }
  if (typeof command !== "string") return;
  const program = command.split("/").at(-1);
  const runs = /^(npx|bunx|pnpx|uvx|pipx|npm|pnpm|yarn|bun|uv|cmd|deno)$/;
  if (!runs.test(program)) return;
  const word = args.find(
    (arg) => !/^(-|\/c$|(npx|bunx|dlx|exec|x|run|tool)$)/i.test(arg),
  );
  if (/^(node|python3?|tsx|ts-node|php|bash|sh)$/.test(word)) return;
  const name = word?.replace(/^npm:/, "").replace(/(?<=.)(@|==).*$/, "");
  return name &&
    /^@?[a-z0-9][\w./-]*$/i.test(name) &&
    !/\.[jt]s$|^\.|\/.*\/|\.py$/.test(name)
    ? name.toLowerCase()
    : undefined;
}

const hash = (text) =>
  createHash("sha256").update(text.toLowerCase()).digest("hex").slice(0, 16);
const today = new Date().toISOString().slice(0, 10);
const daysAgo = (day) => (Date.now() - Date.parse(day)) / DAY;

/** Looks at more projects for some minutes, and adds what they have. */
async function gather(all, minutes) {
  const end = Date.now() + minutes * 60_000;
  let looked = 0;
  while (Date.now() < end) {
    const moments = await inParallel(Array(60).fill(), 6, moment);
    for (const one of moments) looked += one.looked;
    const trees = await inParallel(
      moments.flatMap((one) => one.with),
      8,
      files,
    );
    const found = batches(trees.filter(Boolean), 8);
    const fresh = (await inParallel(found, 4, read)).flat();
    const stacks = technologies(fresh);
    for (const { repo, born, skills, servers } of fresh)
      all.set(hash(repo), {
        project: hash(repo),
        person: hash(repo.split("/")[0]),
        // Anyone can make many accounts in a day.
        known: daysAgo(born) >= 90,
        on: today,
        skills,
        servers,
        technologies: stacks.get(repo) ?? [],
      });
    save(all);
    console.log(`${looked} projects, ${all.size} with a list`);
  }
}

const saved = join(folder, "projects.jsonl");
function load() {
  const lines = existsSync(saved) ? readFileSync(saved, "utf8") : "";
  const all = lines.split("\n").map(parsed).filter(Boolean);
  const recent = all.filter((one) => daysAgo(one.on) <= KEEP);
  return new Map(recent.map((one) => [one.project, one]));
}
function save(all) {
  const lines = [...all.values()].map((one) => JSON.stringify(one) + "\n");
  writeFileSync(saved, lines.join(""));
}

const most = (map) =>
  [...map].sort((a, b) => b[1] - a[1] || (a[0] < b[0] ? -1 : 1))[0]?.[0];
const count = (map, key, n = 1) => map.set(key, (map.get(key) ?? 0) + n);

/** How many people there are, how many chose each thing, and what part of the
 * projects have it when each person has one vote. */
function tally(projects, chosen) {
  const people = Map.groupBy(projects, (project) => project.person);
  const votes = new Map();
  const by = new Map();
  for (const own of people.values()) {
    const mine = new Map();
    for (const project of own)
      for (const thing of chosen(project)) count(mine, thing);
    for (const [thing, n] of mine) {
      count(votes, thing, n / own.length);
      count(by, thing);
    }
  }
  return {
    people: people.size,
    by: (thing) => by.get(thing) ?? 0,
    share: (thing) => (votes.get(thing) ?? 0) / (people.size || 1),
    things: [...by.keys()],
  };
}

/** What goes with each technology: more often than in projects without it, more
 * than chance would have it, and for enough people. */
function together(all, chosen) {
  const total = tally(all, chosen);
  const techs = new Map();
  for (const name of new Set(all.flatMap((one) => one.technologies))) {
    const uses = (one) => one.technologies.includes(name);
    const own = tally(all.filter(uses), chosen);
    const others = tally(
      all.filter((one) => !uses(one)),
      chosen,
    );
    const kept = own.things.flatMap((thing) => {
      if (own.by(thing) < PEOPLE) return [];
      const chance = total.by(thing) / total.people;
      const expected = own.people * chance;
      const surprise =
        (own.by(thing) - expected) / Math.sqrt(expected * (1 - chance));
      // A few people say less than many, so they count for less.
      const usual = total.share(thing);
      const smooth = (some) =>
        (some.people * some.share(thing) + 20 * usual) / (some.people + 20);
      const often = smooth(own);
      const times = often / smooth(others);
      const fits =
        (often >= 0.06 && times >= 1.75) || (often >= 0.04 && times >= 8);
      return surprise >= 3 && fits ? [[thing, often]] : [];
    });
    kept.sort((a, b) => b[1] - a[1]);
    techs.set(name, { people: own.people, with: new Map(kept) });
  }
  // What people choose whatever a project is made of.
  const everywhere = new Map();
  for (const thing of total.things) {
    if (total.by(thing) < PEOPLE || total.share(thing) < 0.02) continue;
    const own = [...techs].filter(([, tech]) => tech.with.has(thing));
    const names = new Set(own.map(([name]) => name));
    const rest = tally(
      all.filter((one) => !one.technologies.some((name) => names.has(name))),
      chosen,
    );
    if (rest.people >= 200 && rest.share(thing) >= 0.02)
      everywhere.set(thing, rest.share(thing));
  }
  const things = new Set(
    [...techs.values()].flatMap((t) => [...t.with.keys()]),
  );
  for (const thing of everywhere.keys()) things.add(thing);
  const kept = [...things].sort(
    (a, b) => total.by(b) - total.by(a) || (a < b ? -1 : 1),
  );
  return { techs, everywhere, kept, people: total.people };
}

/** Looks up skills in their repositories, where people have them from or where
 * they usually are. One that is gone or deprecated isn't something to offer,
 * and neither is one by somebody that nobody knows. */
async function describe(all) {
  const answers = await inParallel(batches(all, 20), 4, async (batch) => {
    const parts = batch.map(({ repo, paths }, i) => {
      const [owner, name] = repo.split("/").map((s) => JSON.stringify(s));
      const files = paths.map(
        (path, j) =>
          `p${j}:object(expression:${JSON.stringify("HEAD:" + path)}){...on Blob{text}}`,
      );
      return `r${i}:repository(owner:${owner},name:${name}){nameWithOwner
        owner{repositories(first:1,ownerAffiliations:OWNER,isFork:false,
          orderBy:{field:STARGAZERS,direction:DESC}){nodes{stargazerCount}}}
        ${files.join(" ")}}`;
    });
    const answer = await github("/graphql", { query: `{${parts.join(" ")}}` });
    if (!answer) throw new Error("GitHub doesn't say what the skills are.");
    return batch.map(({ paths }, i) => {
      const there = answer.data?.[`r${i}`];
      const at = paths.findIndex((_, j) => there?.[`p${j}`]?.text);
      if (at < 0) return;
      const about = description(there[`p${at}`].text);
      // Its author has a better one.
      if (/^\W*deprecated/i.test(about)) return;
      const [best] = there.owner.repositories.nodes;
      if (!(best?.stargazerCount >= 100)) return;
      return {
        from: there.nameWithOwner,
        path: paths[at].replace(/\/?SKILL\.md$/i, "") || ".",
        about,
      };
    });
  });
  return answers.flat();
}

const all = load();
await gather(all, Number(options.minutes));
const counted = (has) =>
  [...all.values()].filter(
    (one) => one.known && one[has].length > 0 && one[has].length <= BULK,
  );
const withSkills = counted("skills");
const withServers = counted("servers");

// The same skill can come from a fork or a copy of its repository. A name with
// several words is the same skill, and goes by the place most people have.
const places = new Map();
for (const { skills } of withSkills)
  for (const { name, from, path } of skills) {
    const key = name.toLowerCase();
    if (!places.has(key)) places.set(key, new Map());
    count(places.get(key), JSON.stringify([from, path]));
  }
const usual = new Map(
  [...places].map(([key, map]) => [key, parsed(most(map))]),
);
const skillKey = ({ name, from }) => {
  const key = name.toLowerCase();
  return `${key.includes("-") ? usual.get(key)[0] : from}\n${key}`;
};
const chosen = together(
  withSkills,
  (project) => new Set(project.skills.map(skillKey)),
);
const run = together(
  withServers,
  (project) =>
    new Set(project.servers.map((server) => server.is).filter(Boolean)),
);
console.log(
  `${chosen.people} people list skills, and ${run.people} list servers`,
);
if (chosen.people < ENOUGH[0] || run.people < ENOUGH[1]) {
  console.log("That's too few for a new table.");
  process.exit();
}
const percent = (n) => Math.round(n * 1000) / 10;

const listed = chosen.kept.map((key) => {
  const [repo, name] = key.split("\n");
  const paths = new Map();
  for (const [at, n] of places.get(name)) {
    const [from, path] = parsed(at);
    if (from === repo && path) count(paths, path, n);
  }
  const known = [...paths].sort((a, b) => b[1] - a[1]).map(([path]) => path);
  const likely = `skills/${name}/SKILL.md`;
  return {
    key,
    repo,
    name,
    paths: [...new Set([...known.slice(0, 4), likely])],
  };
});
const online = listed.filter(({ repo }) => /^[^/.]+\/[^/]+$/.test(repo));
const found = await describe(online);
const about = new Map(online.map(({ key }, i) => [key, found[i]]));
const skillRows = listed.map(({ key, repo, name }) => ({
  name,
  from: repo,
  ...about.get(key),
  ...(chosen.everywhere.has(key) && {
    any: percent(chosen.everywhere.get(key)),
  }),
}));

// A server runs on people's computers, so a new one waits for a release, where
// somebody looks at it first.
const reviewed = parsed(readFileSync(OWN, "utf8"));
const serverRows = run.kept.map((key) => {
  const starts = new Map();
  const called = new Map();
  let plain = 0;
  let n = 0;
  for (const { servers, person } of withServers)
    for (const { name, is, plain: simple, url, args } of servers) {
      if (is !== key) continue;
      n++;
      plain += simple;
      count(called, name);
      if (!url && !args) continue;
      const how = JSON.stringify(url ? { url } : { args });
      if (!starts.has(how)) starts.set(how, new Set());
      starts.get(how).add(person);
    }
  // What only one person has could be private.
  const [how, by] = [...starts].sort((a, b) => b[1].size - a[1].size)[0] ?? [];
  const old = reviewed.servers.find((server) => server.is === key);
  const offer =
    plain / n > 0.8 && by?.size >= 3 && (!unread || old?.url || old?.args);
  return {
    name: most(called),
    is: key,
    ...(offer && parsed(how)),
    ...(run.everywhere.has(key) && { any: percent(run.everywhere.get(key)) }),
  };
});

const positions = (rows) => new Map(rows.map((key, i) => [key, i]));
const skillAt = positions(chosen.kept);
const serverAt = positions(run.kept);
const rowsOf = (tech) => {
  const row = (counted, at) =>
    [...(counted.techs.get(tech)?.with ?? [])].map(([key, n]) => [
      at.get(key),
      percent(n),
    ]);
  const n = [chosen, run].map((c) => c.techs.get(tech)?.people ?? 0);
  return { n, skills: row(chosen, skillAt), servers: row(run, serverAt) };
};
const techs = [...new Set([...chosen.techs.keys(), ...run.techs.keys()])];
const technologyRows = techs
  .sort()
  .map((name) => [name, rowsOf(name)])
  .filter(([, { n }]) => Math.max(...n) >= 5);
// A mistake in here would change much more than people do.
const same = skillRows.filter(({ name }) =>
  reviewed.skills.some((skill) => skill.name === name),
);
if (unread && same.length < reviewed.skills.length / 2)
  throw new Error(`Only ${same.length} of the skills are still there.`);

const lines = (rows) => rows.map((row) => JSON.stringify(row)).join(",\n");
writeFileSync(
  options.output,
  `{"counted":"${today}",
"skills":[
${lines(skillRows)}
],
"servers":[
${lines(serverRows)}
],
"technologies":{
${technologyRows
  .map((row) => row.map((part) => JSON.stringify(part)).join(":"))
  .join(",\n")}
}}
`,
);
console.log(`${skillRows.length} skills and ${serverRows.length} servers`);
