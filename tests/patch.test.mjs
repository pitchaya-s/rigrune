import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { apply, diff } from "../ui/lib/patch.ts";

test("a patch leads to the same value as in Rust", () => {
  const cases = JSON.parse(
    readFileSync(new URL("patch.json", import.meta.url), "utf8"),
  );
  for (const [old, next, patch] of cases)
    if (patch) {
      assert.deepEqual(apply(old, patch), next);
      assert.deepEqual(apply(old, diff(old, next)), next);
    }
  const old = { b: { c: [] }, d: 1 };
  const next = apply(old, { "+": { a: { "=": 1 }, d: { "=": 2 } } });
  assert.deepEqual(Object.keys(next), ["a", "b", "d"]);
  assert.equal(next.b, old.b);
  assert.deepEqual(diff({ a: 1, b: 2 }, { a: 1, b: undefined }), {
    "-": ["b"],
  });
  assert.equal(diff({ a: 1 }, { a: 1, b: undefined }), undefined);
});
