import test from "node:test";
import assert from "node:assert/strict";
import { differences } from "../ui/deploy/comparison.ts";

function side(...values) {
  const items = values.map((_, i) => ({
    id: String(i),
    kind: "Skill",
    name: "alpha",
  }));
  return { items, digests: { ...values } };
}

test("only equal portable content establishes a comparison baseline", () => {
  const base = { "Skill · alpha": "same" };
  const status = (a, b) => differences(side(a), side(b), base)[0];
  assert.equal(status("old", "old").shared, "old");
  assert.equal(status("new", "same").state, "Left changed");
  assert.equal(status("same", "new").state, "Right changed");
  assert.equal(status("new", "other").state, "Conflict");
  assert.equal(status("new", "other").shared, null);
  assert.equal(differences(side("a"), side("b"), {})[0].state, "Different");
});
test("comparison distinguishes missing files, unsafe exports and ambiguous names", () => {
  const state = (a, b) => differences(a, b, {})[0].state;
  assert.equal(state(side("a"), side()), "Left only");
  assert.equal(state(side(), side("b")), "Right only");
  assert.equal(state(side(null), side(null)), "Unavailable");
  assert.equal(state(side("a", "a"), side("a")), "Duplicate name");
});
