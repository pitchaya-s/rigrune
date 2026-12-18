import test from "node:test";
import assert from "node:assert/strict";
import { mkdirSync, writeFileSync, existsSync } from "node:fs";
import { join } from "node:path";
import { desktop, chooseOption } from "./fixture.mjs";

test("versions and confirmed native upgrades follow the selected machine", async (t) => {
  const { left, right, page, click } = await desktop(t);
  const dir = join(right.home, ".local/bin");
  mkdirSync(dir, { recursive: true });
  writeFileSync(
    join(dir, "kiro-cli"),
    `#!/bin/sh
 case "$*" in
  --version) if [ -f "$HOME/upgraded" ]; then echo 2.0.0; else echo 1.9.0; fi ;;
  "update --check") echo "Update available: 1.9.0 → 2.0.0";;
  update) echo ok > "$HOME/upgraded";;
  *) exit 1;;
 esac
 `,
    { mode: 0o700 },
  );
  await click("Usage & accounts");
  await click("Accounts");
  await chooseOption(page, "Machine scope", "lab");
  await page.getByRole("switch", { name: "Show harness details" }).click();
  await page.getByText("v1.9.0", { exact: true }).waitFor();
  assert.equal(await page.getByText("Upgrade to 2.0.0").count(), 0);
  await click("Check for updates");
  await click("Upgrade to 2.0.0");
  await page
    .getByRole("dialog")
    .getByText(/v1\.9\.0 to v2\.0\.0 on lab/)
    .waitFor();
  await click("Cancel");
  assert.equal(existsSync(join(right.home, "upgraded")), false);
  await click("Upgrade to 2.0.0");
  await click("Upgrade");
  await page.getByText("v2.0.0", { exact: true }).waitFor();
  assert.equal(existsSync(join(left.home, "upgraded")), false);
  assert.equal(existsSync(join(right.home, "upgraded")), true);
  await chooseOption(page, "Switch machine", "This computer");
  assert.equal(await page.getByText("v2.0.0", { exact: true }).count(), 0);
});
