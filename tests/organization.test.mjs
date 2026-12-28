import test from "node:test";
import assert from "node:assert/strict";
import {
  matches,
  organizeDraft,
  propose,
  suggested,
} from "../ui/library/organization.ts";
import { depthOf, sortCollections } from "../ui/lib/collections.ts";
import { editLabels, joinServers } from "../ui/library/sharedServers.ts";

const home = "/home/sam";
const skill = (name) => ({
  kind: "Skill",
  name,
  id: name,
  path: "/skills/" + name,
  readers: ["Codex"],
  scope: "Home",
  description: "",
});
const server = (name) => ({
  ...skill(name),
  kind: "MCP",
  description: "Server declared in mcpServers. Connection values stay private.",
});
const catalog = () => ({
  groups: ["Web", "Web/Frontend"],
  labels: {},
  filters: {},
  sources: [],
  projects: [],
  origins: {},
});

test("MCP metadata does not classify every server as a backend tool", () => {
  assert.deepEqual(suggested(server("notes")), []);
  assert.deepEqual(suggested(server("playwright")), ["testing"]);
  assert.deepEqual(suggested(server("postgresql")), ["database"]);
});

test("suggestions reuse unambiguous subcollections and require a choice for duplicate names", () => {
  const c = catalog();
  const s = skill("react-hooks");
  assert.equal(propose([s], c, home)[0].group, "Web/Frontend");
  c.groups.push("Mobile/Frontend");
  assert.equal(propose([s], c, home)[0].group, "");
});

test("saved filters use tags and readers without touching organized items or settings", () => {
  const c = catalog();
  c.filters["Reading list"] = {
    kind: "Skill",
    reader: "Codex",
    query: "#read",
  };
  c.labels.notes = { favorite: true, groups: [], tags: ["Read"] };
  c.labels.react = { favorite: false, groups: ["Web"], tags: ["read"] };
  const before = structuredClone(c);
  const draft = propose(
    [
      skill("notes"),
      skill("react"),
      { ...skill("playwright"), kind: "Settings" },
    ],
    c,
    home,
  );
  assert.deepEqual(c, before);
  assert.equal(draft.length, 1);
  assert.equal(draft[0].group, "Reading list");
  organizeDraft(c, draft);
  assert.deepEqual(c.labels.notes, {
    favorite: true,
    groups: ["Reading list"],
    tags: ["Read"],
  });
  assert.deepEqual(c.labels.react, before.labels.react);
});

test("review can redirect, omit individual matches and apply overlapping suggestions once", () => {
  const c = catalog();
  const draft = propose(
    [skill("react-testing"), skill("vue"), server("playwright")],
    c,
    home,
  );
  draft.find((d) => d.title === "Frontend").included.delete("vue");
  draft.find((d) => d.title === "Testing").group = "Development/QA";
  organizeDraft(c, draft);
  organizeDraft(c, draft);
  assert.equal(c.labels.vue, undefined);
  assert.deepEqual(c.labels["react-testing"].groups, [
    "Web/Frontend",
    "Development/QA",
  ]);
  assert.deepEqual(c.labels.playwright.groups, ["Development/QA"]);
  assert.deepEqual(c.groups, [
    "Web",
    "Web/Frontend",
    "Development",
    "Development/QA",
  ]);
});

test("a reader only matches in the scope where the resource is visible", () => {
  const c = catalog();
  const item = {
    ...server("knowledge"),
    readers: ["Claude Code", "Codex"],
    locations: { Home: ["Codex"], "/projects/web": ["Claude Code"] },
  };
  c.filters.Tools = {
    kind: "MCP",
    query: "",
    location: "/projects/web",
    reader: "Codex",
  };
  assert.deepEqual(propose([item], c, home), []);
  c.filters.Tools.reader = "Claude Code";
  assert.equal(propose([item], c, home)[0].group, "Tools");
});

test("a word from the path to home does not match everything kept there", () => {
  const item = { ...skill("lint"), path: home + "/.claude/skills/lint" };
  const found = (query) =>
    matches(
      item,
      { tags: [], groups: [] },
      { query, kind: "All", reader: "" },
      home,
    );
  assert.equal(found("sam"), false);
  assert.equal(found("~/.claude lint"), true);
  assert.equal(found(home + "/.claude/skills"), true);
});

test("a pinned collection leaves its folder and every other one keeps its place", () => {
  const catalog = {
    groups: ["Code", "Code/Rust", "Code/Rust/Async", "Code/Web", "app", "Zoo"],
    pinned: ["Zoo", "Code/Rust"],
    order: ["Zoo", "app", "Code/Web"],
  };
  const memberships = { app: { a: [] }, "Code/Web": { a: [], b: [] } };
  const order = (sort) => sortCollections({ catalog, memberships }, sort);
  const pinned = ["Code/Rust", "Code/Rust/Async", "Zoo"];
  assert.deepEqual(order("name"), [...pinned, "app", "Code", "Code/Web"]);
  assert.deepEqual(order("size"), [...pinned, "app", "Code", "Code/Web"]);
  assert.deepEqual(order("custom"), [
    "Zoo",
    "Code/Rust",
    "Code/Rust/Async",
    "app",
    "Code",
    "Code/Web",
  ]);
  assert.deepEqual(
    ["Code/Rust", "Code/Rust/Async", "Code/Web"].map((g) =>
      depthOf(catalog, g),
    ),
    [0, 1, 1],
  );
});

test("a shared server is one resource and keeps what each entry has", () => {
  const entry = (id, readers, scope = "Home") => ({
    ...server("docs"),
    id,
    readers,
    scope,
    locations: { [scope]: readers },
  });
  const [codex, claude] = ["codex#docs", "claude#docs"];
  const source = {
    home,
    inventory: {
      warnings: [],
      items: [
        entry(claude, ["Claude Code"]),
        entry(codex, ["Library"], "Paused"),
        skill("review"),
      ],
      shared: { [claude]: codex, [codex]: codex },
    },
    memberships: { Web: { [claude]: ["Direct"], review: ["Direct"] } },
    assignments: [
      { target: { group: "Web" }, claims: { "/x": [claude, codex] } },
    ],
    catalog: {
      ...catalog(),
      recipes: { Web: { includes: [], filters: [], omit: [claude] } },
      labels: {
        [claude]: { favorite: true, groups: ["Web"], tags: ["a", "b"] },
        [codex]: { favorite: false, groups: ["Tools"], tags: [] },
      },
    },
  };
  const shown = joinServers(source);
  assert.deepEqual(
    shown.inventory.items.map((r) => [r.id, r.readers, r.scope, r.locations]),
    [
      [codex, ["Claude Code"], "Home", { Home: ["Claude Code"] }],
      ["review", ["Codex"], "Home", undefined],
    ],
  );
  assert.deepEqual(Object.keys(shown.memberships.Web).sort(), [
    codex,
    "review",
  ]);
  assert.deepEqual(shown.assignments[0].claims, { "/x": [codex] });
  assert.deepEqual(shown.catalog.recipes.Web.omit, [codex]);
  assert.deepEqual(shown.catalog.labels[codex], {
    favorite: true,
    groups: ["Web", "Tools"],
    tags: ["a", "b"],
  });

  // An edit leaves alone what it doesn't change, so that nothing is lost
  // when the entries are separated again.
  const { labels } = source.catalog;
  editLabels(source.catalog, codex, source.inventory.shared, (l) => {
    l.groups = [...l.groups.filter((g) => g !== "Web"), "New"];
    l.tags = l.tags.filter((tag) => tag !== "a");
  });
  assert.deepEqual(labels[claude], { favorite: true, groups: [], tags: ["b"] });
  assert.deepEqual(labels[codex], {
    favorite: false,
    groups: ["Tools", "New"],
    tags: [],
  });
});
