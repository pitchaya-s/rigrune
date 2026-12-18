import test from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { join, resolve } from "node:path";
import { desktop } from "./fixture.mjs";

test("CLI and GUI share device preferences without changing catalog revision", async (t) => {
  const { page, left, click } = await desktop(t);
  const cli = (...args) =>
    JSON.parse(
      execFileSync(resolve("target/debug/rigrune"), [...args, "--json"], {
        env: { HOME: left.home, XDG_DATA_HOME: join(left.home, "data") },
        encoding: "utf8",
      }),
    );
  const rev = cli("catalog").version;
  cli("settings", "set", "theme", "dark");
  cli("settings", "set", "accounts:details", "true");
  await page.reload();
  await page.locator('html[data-theme="dark"]').waitFor();
  await click("Usage & accounts");
  await click("Accounts");
  const details = page.getByRole("switch", { name: "Show harness details" });
  assert.equal(await details.getAttribute("aria-checked"), "true");
  await details.click();
  await page.waitForFunction(
    async () =>
      (await window.execute({ request: { action: "preferences" } }))[
        "accounts:details"
      ] === false,
  );
  assert.equal(cli("settings", "get", "accounts:details"), false);
  assert.equal(cli("catalog").version, rev);
});
