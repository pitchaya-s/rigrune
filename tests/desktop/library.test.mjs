import test from "node:test";
import assert from "node:assert/strict";
import { lstatSync } from "node:fs";
import { join } from "node:path";
import { desktop } from "./fixture.mjs";

test("collection merge, divergence and recovery after a lost deployment reply", async (t) => {
  const { page, left, right, click } = await desktop(t);
  await page.locator("aside button").filter({ hasText: "Review" }).click();
  await page.getByTitle("Share collection").click();
  await click("Review and share");
  await page.getByLabel("Destination").selectOption("lab");
  await click("Review merge on lab");
  await page.getByText(/Reuse Skill:alpha/).waitFor();
  await click("Merge collection");
  await page.getByText(/Added Review to lab/).waitFor();
  await click("Close");
  assert.equal(right.execute({ action: "scan" }).inventory.items.length, 1);

  await click("Deploy & sync");
  await click("Connect lab");
  await click("Compare");
  await click("Compare now");
  await page.getByText("In sync", { exact: true }).waitFor();
  left.edit("local");
  right.edit("remote");
  await click("Compare now");
  await page.getByText("Conflict", { exact: true }).waitFor();
  await click("Deploy");
  for (const machine of ["This computer", "lab"]) {
    await click(machine + " · ~/project");
    for (const harness of ["Codex", "Claude Code"])
      await click(["Review", machine, "~/project", harness, "Off"].join(" · "));
  }
  await click("Review 4 destinations");
  await click("Apply to 2 machines");
  await page.getByText("Applied", { exact: true }).waitFor();
  await page.getByText(/Unconfirmed.*Dropped response/).waitFor();
  await click("Machines");
  await page.getByRole("button", { name: /Check outcome/ }).click();
  await page.getByText(/lab · Applied/).waitFor();
  assert.equal(
    await page.getByRole("button", { name: /Check outcome/ }).count(),
    0,
  );
  for (const { project, execute } of [left, right]) {
    assert.equal(execute({ action: "scan" }).history.events.length, 1);
    for (const dir of [".agents", ".claude"])
      assert(lstatSync(join(project, dir, "skills/alpha")).isSymbolicLink());
  }
});

test("library and deployment controls pass automated accessibility checks", async (t) => {
  const { page, click } = await desktop(t);
  const check = async () => {
    const issues = await page.evaluate(async () => {
      // Let colour transitions from a theme switch settle before auditing.
      await Promise.all(
        document
          .getAnimations()
          .filter((a) => a instanceof CSSTransition)
          .map((a) => a.finished.catch(() => {})),
      );
      const result = await window.axe.run(document, {
        runOnly: { type: "tag", values: ["wcag2a", "wcag2aa", "wcag21aa"] },
      });
      return result.violations.map((v) => [v.id, v.nodes[0].failureSummary]);
    });
    assert.deepEqual(issues, []);
  };
  await check();
  await click("Discover");
  await check();
  await click("Library");
  await page.emulateMedia({ colorScheme: "dark" });
  await check();
  await click("Deploy & sync");
  await check();
});
