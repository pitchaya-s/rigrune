// Refresh the rules that tell which technologies a project uses.
//
// Reads specfy/stack-analyser (MIT licensed). Its rules are parsed as data, so
// none of its code runs. RigRune's own additions are in src/stack/own.json.
//
//   git clone --depth 1 https://github.com/specfy/stack-analyser FOLDER
//   node scripts/update-stack-rules.mjs FOLDER
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { parseAst } from "rolldown/parseAst";

const OUTPUT = new URL("../src/stack/rules.json", import.meta.url);
// These say nothing about how to work on a project.
const LEFT_OUT = new Set(["iconset", "package_manager"]);
const PLAIN = new Set(
  "github github.pages gitlab nodejs css scss jsx prettier eslint".split(" "),
);
const SYSTEMS = {
  docker: "docker",
  githubAction: "action",
  golang: "go",
  npm: "npm",
  php: "php",
  python: "python",
  ruby: "ruby",
  rust: "rust",
  terraform: "terraform",
  "terraform.resource": "resource",
};

const source = process.argv[2];
if (!source) throw new Error("Name the folder of stack-analyser");
const files = (dir) =>
  readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) return files(path);
    return /(?<!\.test)\.ts$/.test(entry.name) ? [path] : [];
  });

function value(node) {
  switch (node.type) {
    case "Literal":
      return node.regex ? { regex: node.regex.pattern } : node.value;
    case "ArrayExpression":
      return node.elements.map(value);
    case "ObjectExpression":
      return Object.fromEntries(
        node.properties
          .filter((p) => p.type === "Property")
          .map((p) => [p.key.name ?? p.key.value, value(p.value)]),
      );
  }
}

/** The patterns there are, with a star for whatever may be in that place. */
function pattern(text) {
  if (typeof text === "string") return [text.toLowerCase()];
  if (!text?.regex) return [];
  let rest = text.regex;
  const start = rest.startsWith("^") ? "" : "*";
  const end = rest.endsWith("$") ? "" : "*";
  rest = rest.replace(/^\^|\$$/g, "").replace(/\([^)]*\)\?/g, "");
  let all = [rest];
  const choice = /\(([\w|]+)\)/.exec(rest);
  if (choice)
    all = choice[1].split("|").map((one) => rest.replace(choice[0], one));
  return all.map((one) => {
    const plain = one.replace(/(?<!\\)\.\+/g, "*").replace(/\\(.)/g, "$1");
    if (/[()[\]{}|+?]/.test(plain)) throw new Error("Unknown pattern " + one);
    return (start + plain + end).toLowerCase();
  });
}

const rules = [];
function add(rule) {
  if (LEFT_OUT.has(rule.type) || PLAIN.has(rule.tech)) return;
  const uses = {};
  for (const { type, name } of rule.dependencies ?? [])
    if (SYSTEMS[type]) (uses[SYSTEMS[type]] ??= []).push(...pattern(name));
  // A file in a folder is found by the name of the file.
  const list = [rule.files ?? []].flat();
  const named = list.filter((f) => typeof f !== "object").flatMap(pattern);
  const matched = list.filter((f) => f?.regex && !f.regex.includes("/"));
  for (const { regex } of matched)
    named.push(
      ...pattern({ regex: "^" + regex.replace(/^\^|\$$/g, "") + "$" }),
    );
  const code = rule.type === "language" ? rule.extensions : undefined;
  rules.push({
    id: rule.tech,
    name: rule.name,
    kind: rule.type,
    ...(Object.keys(uses).length && { uses }),
    ...(named.length && { files: [...new Set(named)] }),
    ...(code && { code: code.map((e) => e.slice(1)) }),
  });
}
for (const file of files(join(source, "src/rules"))) {
  const walk = (node) => {
    if (!node || typeof node !== "object") return;
    if (Array.isArray(node)) return node.forEach(walk);
    const [first] = node.arguments ?? [];
    if (node.callee?.name === "register" && first?.type === "ObjectExpression")
      add(value(first));
    Object.values(node).forEach(walk);
  };
  walk(parseAst(readFileSync(file, "utf8"), { lang: "ts" }).body);
}
const found = rules.filter((r) => r.uses || r.files || r.code);
found.sort((a, b) => (a.id < b.id ? -1 : 1));
writeFileSync(
  OUTPUT,
  "[\n" + found.map((r) => JSON.stringify(r)).join(",\n") + "\n]\n",
);
console.log(`Wrote ${found.length} rules`);
