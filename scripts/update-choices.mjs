// Refresh what people choose for the technologies of their projects.
//
// Public repositories list their skills in skills-lock.json, which npx skills
// writes, and their MCP servers in .mcp.json. This counts which of them go with
// which technologies, and RigRune suggests from that. The result has counts and
// the names of skills and servers, and nothing about a project.
//
//   cargo build --release
//   node scripts/update-choices.mjs [FOLDER]
//
// It signs in with the GitHub CLI and takes a few hours, because GitHub limits
// requests by the hour and this leaves some for your other tools.
// FOLDER keeps what was read, so that a second run goes on from there. Nothing
// from a repository is run.
import { execFileSync } from "node:child_process";
import {
  appendFileSync,
  createReadStream,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  realpathSync,
  rmSync,
  truncateSync,
  writeFileSync,
} from "node:fs";
import { createInterface } from "node:readline";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";

const OUTPUT = new URL("../src/stack/choices.json", import.meta.url);
const RIGRUNE = resolve("target/release/rigrune");
const MANY = 7500;
/** Whoever installs more than this didn't choose them for the project. */
const BULK = 40;
/** Projects by one person or team, so that nobody decides for everyone. */
const OWNER = 8;
/** Requests to leave for other tools, of the 5,000 that GitHub allows an hour. */
const RESERVE = 1000;

const folder = process.argv[2] ?? mkdtempSync(join(tmpdir(), "choices-"));
mkdirSync(folder, { recursive: true });
const token = execFileSync("gh", ["auth", "token"], { encoding: "utf8" });
const sleep = (seconds) => new Promise((r) => setTimeout(r, seconds * 1000));

async function github(path, body) {
  for (let attempt = 0; attempt < 5; attempt++) {
    const answer = await fetch("https://api.github.com" + path, {
      method: body ? "POST" : "GET",
      body: body && JSON.stringify(body),
      headers: {
        authorization: "Bearer " + token.trim(),
        "user-agent": "rigrune-choices",
      },
    }).catch(() => undefined);
    if (answer?.ok) {
      const { headers } = answer;
      const left = Number(headers.get("x-ratelimit-remaining") ?? RESERVE);
      // Other tools sign in as the same person.
      if (left < RESERVE && headers.get("x-ratelimit-resource") === "core")
        await sleep(headers.get("x-ratelimit-reset") - Date.now() / 1000 + 2);
      const found = await answer.json();
      // GraphQL says that it had enough in an answer that looks fine.
      if (found.data || !found.errors) return found;
      const limits = await github("/rate_limit");
      const { remaining, reset } = limits.resources.graphql;
      const wait = remaining ? 5 : reset - Date.now() / 1000 + 2;
      console.log(`${found.errors[0].message} Trying again`);
      await sleep(wait);
      continue;
    }
    if ([404, 409, 422, 451].includes(answer?.status)) return;
    const { headers } = answer ?? {};
    const reset = Number(headers?.get("x-ratelimit-reset") ?? 0);
    const spent = headers?.get("x-ratelimit-remaining") === "0";
    const wait = Number(headers?.get("retry-after") ?? 0);
    await sleep(
      wait || (spent ? reset - Date.now() / 1000 + 2 : 5 * (attempt + 1)),
    );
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

/** Names of repositories with a file at the top. A search ends after 1,000
 * results, so there is one for each range of sizes. */
async function repositories(file, sizes) {
  const saved = join(folder, file.replace(/\W/g, "") + ".names.json");
  if (existsSync(saved)) return JSON.parse(readFileSync(saved, "utf8"));
  const names = new Set();
  for (const [i, from] of sizes.slice(0, -1).entries())
    for (let page = 1; page <= 3; page++) {
      const query = `filename:${file} path:/ size:${from + 1}..${sizes[i + 1]}`;
      const found = await github(
        `/search/code?per_page=100&page=${page}&q=${encodeURIComponent(query)}`,
      );
      for (const { path, repository } of found?.items ?? [])
        if (path === file && !repository.fork && !repository.private)
          names.add(repository.full_name);
      console.log(`${file}: ${names.size} repositories`);
      await sleep(6.5);
      if ((found?.items.length ?? 0) < 100) break;
    }
  // In an order that has nothing to do with their size.
  const mixed = [...names].sort((a, b) => hash(a) - hash(b));
  writeFileSync(saved, JSON.stringify(mixed));
  return mixed;
}
const hash = (text) =>
  [...text].reduce((h, c) => (Math.imul(h, 31) + c.charCodeAt(0)) >>> 0, 7);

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
async function files(repo) {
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
  return { repo, files: all.slice(0, 6000), read };
}

const parsed = (text) => {
  try {
    return JSON.parse(text);
  } catch {
    return undefined;
  }
};

/** The skills a project asks for, by name, with where each is from. */
function skills(text) {
  const all = Object.entries(parsed(text)?.skills ?? {});
  return all.map(([name, { source, skillPath } = {}]) => ({
    name,
    source: typeof source === "string" ? source : "",
    path: typeof skillPath === "string" ? skillPath : "",
  }));
}

/** How the servers of a project start. Values stay out: some people commit
 * a key. */
function servers(text) {
  const all = Object.entries(parsed(text)?.mcpServers ?? {});
  return all.flatMap(([name, server]) => {
    const { command, args, url, env, headers } = server ?? {};
    const names = [env, headers].flatMap((map) => Object.keys(map ?? {}));
    if (typeof url === "string")
      return [{ name, url: url.replace(/[?#].*/, ""), names }];
    const words = Array.isArray(args) ? args : [];
    return typeof command === "string"
      ? [
          {
            name,
            command,
            args: words.filter((w) => typeof w === "string"),
            names,
          },
        ]
      : [];
  });
}

/** Reads what the package files say, for several repositories at once. */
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
  return batch.flatMap(({ repo, files, read }, i) => {
    const found = answer?.data?.[`r${i}`];
    if (!found) return [];
    const text = (j) => found[`t${j}`]?.text ?? "";
    return [
      {
        repo,
        files,
        skills: skills(text(0)),
        servers: servers(text(1)),
        texts: Object.fromEntries(
          read.map((path, j) => [path, text(j + 2)]).filter(([, t]) => t),
        ),
      },
    ];
  });
}

async function projects(names) {
  const saved = join(folder, "projects.jsonl");
  const all = [];
  if (existsSync(saved))
    for await (const line of createInterface(createReadStream(saved)))
      all.push(parsed(line));
  const known = new Set(all.map((p) => p.repo));
  const rest = names.filter((name) => !known.has(name));
  for (let at = 0; at < rest.length; at += 64) {
    const some = await inParallel(rest.slice(at, at + 64), 8, files);
    const there = some.filter(Boolean);
    const batches = Array.from(
      { length: Math.ceil(there.length / 8) },
      (_, i) => there.slice(i * 8, i * 8 + 8),
    );
    const fresh = (await inParallel(batches, 8, read)).flat();
    all.push(...fresh);
    appendFileSync(saved, fresh.map((p) => JSON.stringify(p) + "\n").join(""));
    console.log(`Read ${at + some.length} of ${rest.length} projects`);
  }
  return all;
}

/** The technologies that RigRune finds, from folders with the package files and
 * empty files of the same sizes. */
function technologies(all) {
  const home = mkdtempSync(join(realpathSync(tmpdir()), "choices-home-"));
  const found = new Map();
  for (let at = 0; at < all.length; at += 100) {
    const some = all.slice(at, at + 100);
    const root = join(home, "projects");
    for (const [i, project] of some.entries()) {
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
    console.log(`Looked at ${at + some.length} of ${all.length} projects`);
  }
  rmSync(home, { recursive: true });
  return found;
}

/** What names a server wherever it's written: its package, or its host. */
export function identity({ url, command, args = [] }) {
  const link = url ?? args.find((arg) => /^https?:\/\//.test(arg));
  if (link) {
    const at = URL.canParse(link) ? new URL(link) : undefined;
    const here = /^(localhost|\d|\[|.*\.(local|internal)$)/;
    return at && !here.test(at.hostname) ? at.hostname : undefined;
  }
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

const most = (map) =>
  [...map].sort((a, b) => b[1] - a[1] || (a[0] < b[0] ? -1 : 1))[0]?.[0];
const count = (map, key, n = 1) => map.set(key, (map.get(key) ?? 0) + n);

/** Leaves out copies of a project, and what one owner has too much of. */
function sample(all, has) {
  const seen = new Set();
  const owners = new Map();
  return all.filter((project) => {
    const chosen = project[has];
    if (!chosen.length || chosen.length > BULK) return false;
    const owner = project.repo.split("/")[0];
    const files = Object.keys(project.texts).sort();
    const key = JSON.stringify([owner, chosen, files]);
    if (chosen.length > 1 && seen.has(key)) return false;
    seen.add(key);
    count(owners, owner);
    return owners.get(owner) <= OWNER;
  });
}

/** What goes with each technology: more often than in projects without it, more
 * than chance would have it, and for at least so many people. With fewer, the
 * share says more about them than about the technology. */
function together(all, stacks, chosen, people) {
  const total = new Map();
  const techs = new Map();
  for (const project of all) {
    const things = chosen(project);
    for (const thing of things) count(total, thing);
    for (const tech of stacks.get(project.repo) ?? []) {
      if (!techs.has(tech)) techs.set(tech, { projects: 0, with: new Map() });
      const one = techs.get(tech);
      one.projects++;
      for (const thing of things) {
        if (!one.with.has(thing)) one.with.set(thing, []);
        one.with.get(thing).push(project.repo.split("/")[0]);
      }
    }
  }
  const share = (thing) => total.get(thing) / all.length;
  const result = new Map();
  for (const [tech, { projects, with: both }] of techs) {
    const kept = [...both].flatMap(([thing, owners]) => {
      const n = owners.length;
      const usual = share(thing);
      const expected = projects * usual;
      const surprise = (n - expected) / Math.sqrt(expected * (1 - usual));
      // A few projects say less than many, so they count for less.
      const often = (n + 20 * usual) / (projects + 20);
      const without =
        (total.get(thing) - n + 20 * usual) / (all.length - projects + 20);
      const times = often / without;
      const fits =
        (often >= 0.06 && times >= 1.75) || (often >= 0.04 && times >= 8);
      return new Set(owners).size >= people && surprise >= 3 && fits
        ? [[thing, often]]
        : [];
    });
    result.set(tech, { projects, with: kept.sort((a, b) => b[1] - a[1]) });
  }
  // What people choose whatever a project is made of.
  const everywhere = new Map();
  for (const [thing, n] of total) {
    if (n < 5 || share(thing) < 0.04) continue;
    const own = [...result].filter(([, t]) =>
      t.with.some(([one]) => one === thing),
    );
    const names = new Set(own.map(([tech]) => tech));
    const rest = all.filter(
      (p) => !(stacks.get(p.repo) ?? []).some((tech) => names.has(tech)),
    );
    const there = rest.filter((project) => chosen(project).has(thing)).length;
    if (rest.length >= 200 && there / rest.length >= 0.05)
      everywhere.set(thing, there / rest.length);
  }
  return { total, share, techs: result, everywhere };
}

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

/** Looks up skills in their repositories, where people have them from or where
 * they usually are. One that is gone or deprecated isn't something to offer. */
async function describe(all) {
  const batches = Array.from({ length: Math.ceil(all.length / 20) }, (_, i) =>
    all.slice(i * 20, i * 20 + 20),
  );
  const answers = await inParallel(batches, 4, async (batch) => {
    const parts = batch.map(({ repo, paths }, i) => {
      const [owner, name] = repo.split("/").map((s) => JSON.stringify(s));
      const files = paths.map(
        (path, j) =>
          `p${j}:object(expression:${JSON.stringify("HEAD:" + path)}){...on Blob{text}}`,
      );
      return `r${i}:repository(owner:${owner},name:${name}){nameWithOwner ${files.join(" ")}}`;
    });
    const answer = await github("/graphql", { query: `{${parts.join(" ")}}` });
    return batch.map(({ paths }, i) => {
      const there = answer?.data?.[`r${i}`];
      const at = paths.findIndex((_, j) => there?.[`p${j}`]?.text);
      if (at < 0) return;
      const about = description(there[`p${at}`].text);
      // Its author has a better one.
      if (/^\W*deprecated/i.test(about)) return;
      return {
        from: there.nameWithOwner,
        path: paths[at].replace(/\/?SKILL\.md$/i, "") || ".",
        about,
      };
    });
  });
  return answers.flat();
}

const names = [
  await repositories(
    "skills-lock.json",
    [
      0, 200, 260, 300, 340, 380, 430, 480, 540, 600, 660, 720, 800, 880, 960,
      1050, 1150, 1250, 1400, 1550, 1700, 1900, 2100, 2400, 2700, 3100, 3600,
      4200, 5000, 6000, 7500, 10000, 14000, 20000, 40000, 200000,
    ],
  ),
  await repositories(
    ".mcp.json",
    [
      40, 90, 110, 130, 150, 170, 190, 210, 240, 270, 300, 340, 380, 430, 490,
      560, 650, 760, 900, 1100, 1400, 2000, 4000,
    ],
  ),
];
const wanted = [names[0].slice(0, MANY + 1500), names[1].slice(0, MANY / 2)];
const all = await projects([...new Set(wanted.flat())]);
const withSkills = sample(all, "skills");
const withServers = sample(all, "servers");
const used = [...new Set([...withSkills, ...withServers])];
const savedStacks = join(folder, "technologies.json");
const stacks = existsSync(savedStacks)
  ? new Map(parsed(readFileSync(savedStacks, "utf8")))
  : technologies(used);
writeFileSync(savedStacks, JSON.stringify([...stacks]));

// The same skill can come from a fork or a copy of its repository. A name with
// several words is the same skill, and goes by the place most people have.
const places = new Map();
for (const project of withSkills)
  for (const { name, source, path } of project.skills) {
    const key = name.toLowerCase();
    if (!places.has(key)) places.set(key, new Map());
    count(places.get(key), JSON.stringify([home(source), path]));
  }
const usual = new Map(
  [...places].map(([key, map]) => [key, parsed(most(map))]),
);
const skillKey = ({ name, source }) => {
  const key = name.toLowerCase();
  const from = key.includes("-") ? usual.get(key)[0] : home(source);
  return `${from}\n${key}`;
};
const chosen = together(
  withSkills,
  stacks,
  (project) => new Set(project.skills.map(skillKey)),
  10,
);
const run = together(
  withServers,
  stacks,
  (project) => new Set(project.servers.map(identity).filter(Boolean)),
  6,
);

const kept = (counted) => {
  const some = new Set(
    [...counted.techs.values()].flatMap((t) => t.with.map(([key]) => key)),
  );
  for (const key of counted.everywhere.keys()) some.add(key);
  return [...some].sort((a, b) => counted.total.get(b) - counted.total.get(a));
};
const percent = (n) => Math.round(n * 1000) / 10;

const listed = kept(chosen).map((key) => {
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

const serverRows = kept(run).map((key) => {
  const starts = new Map();
  const called = new Map();
  let plain = 0;
  let n = 0;
  for (const project of withServers)
    for (const server of project.servers) {
      if (identity(server) !== key) continue;
      const { name, url, args, names } = server;
      n++;
      plain += !names.length;
      count(called, name);
      // What only one project has could be private.
      if (url) count(starts, JSON.stringify({ url }));
      else if (args.every((arg) => arg.length < 60))
        count(starts, JSON.stringify({ args }));
    }
  const [start, times] = [...starts].sort((a, b) => b[1] - a[1])[0] ?? [];
  const { url, args } = times >= 3 ? parsed(start) : {};
  const words = args?.slice(
    args.findIndex((a) => identity({ command: "npx", args: [a] }) === key),
  );
  return {
    name: most(called),
    is: key,
    // One that needs a key or a setting is better set up from its own page.
    ...(plain / n > 0.8 && (url ? { url } : words && { args: words })),
    ...(run.everywhere.has(key) && { any: percent(run.everywhere.get(key)) }),
  };
});

const positions = (rows) => new Map(rows.map((key, i) => [key, i]));
const skillAt = positions(listed.map(({ key }) => key));
const serverAt = positions(kept(run));
const techs = [...new Set([...stacks.values()].flat())].sort();
const rowsOf = (tech) => {
  const row = (counted, at) =>
    (counted.techs.get(tech)?.with ?? []).map(([key, n]) => [
      at.get(key),
      percent(n),
    ]);
  const n = [chosen, run].map((c) => c.techs.get(tech)?.projects ?? 0);
  return { n, skills: row(chosen, skillAt), servers: row(run, serverAt) };
};
const lines = (rows) => rows.map((row) => JSON.stringify(row)).join(",\n");
writeFileSync(
  OUTPUT,
  `{"skills":[
${lines(skillRows)}
],
"servers":[
${lines(serverRows)}
],
"technologies":{
${techs
  .map((name) => [name, rowsOf(name)])
  .filter(([, { n }]) => Math.max(...n) >= 5)
  .map((row) => row.map((part) => JSON.stringify(part)).join(":"))
  .join(",\n")}
}}
`,
);
console.log(
  `${skillRows.length} skills and ${serverRows.length} servers from ${used.length} projects`,
);
