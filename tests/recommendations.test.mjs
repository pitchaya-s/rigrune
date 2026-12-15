import test from "node:test";
import assert from "node:assert/strict";
import { interests, recommend } from "../ui/discover/recommendations.ts";

const skill = (name) => ({ id: name, name, kind: "Skill", description: "" });

test("only broad library topics become recommendation queries, with favorites weighted higher", () => {
  const inventory = {
    items: [
      skill("react-components"),
      skill("vue-starter"),
      skill("private-account"),
      skill("internal"),
    ],
  };
  const labels = {
    "private-account": {
      favorite: true,
      tags: ["secret-tag", "postgres"],
      groups: ["Private Services"],
    },
    internal: { favorite: false, groups: ["Secret/Testing"], tags: [] },
  };
  assert.deepEqual(interests(inventory, { labels }), ["database", "frontend"]);
  assert.deepEqual(
    interests({ items: [skill("private-account")] }, { labels: {} }),
    [],
  );
});

test("recommendations prioritize relevance, exclude installed aliases, and diversify publishers and versions", () => {
  const inventory = {
    items: [skill("react-components")],
    declared_names: { "react-components": "my-components" },
  };
  const entries = [
    { name: "my-components", repo: "test/already", installs: 2000000 },
    { name: "react-components", repo: "test/other", installs: 100000 },
    { name: "react-styles", repo: "one/repo", installs: 1000 },
    { name: "react-styles-v1", repo: "two/copy", installs: 500 },
    { name: "react-guides", repo: "one/repo", installs: 10 },
    { name: "other", repo: "three/other", installs: 2000 },
    { name: "example/local" },
    { name: "example/query", url: "https://example.org/?key=token" },
    { name: "example/server", url: "https://example.org/mcp" },
  ];
  const result = recommend([{ topic: "frontend", entries }], inventory, [
    "frontend",
  ]);
  assert.deepEqual(
    result.map((item) => item.name),
    ["react-styles", "other", "example/server"],
  );
  assert.match(result[0].reason, /react-components/);
});
