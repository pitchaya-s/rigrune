import test from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { join, resolve } from "node:path";
import { desktop } from "./fixture.mjs";

test("CLI and GUI share device preferences without changing catalog revision", async (t) => {
  const { page, left, click, go } = await desktop(t);
  const cli = (...args) =>
    JSON.parse(
      execFileSync(resolve("target/debug/rigrune"), [...args, "--json"], {
        env: { HOME: left.home, XDG_DATA_HOME: join(left.home, "data") },
        encoding: "utf8",
      }),
    );
  const rev = cli("catalog").version;
  cli("settings", "set", "theme", "dark");
  cli("settings", "set", "discover:hideOwned", "true");
  await page.reload();
  await page.locator('html[data-theme="dark"]').waitFor();
  await go("Discover");
  const hide = page.getByRole("button", { name: "Hide in library" });
  assert.equal(await hide.getAttribute("aria-pressed"), "true");
  await hide.click();
  await page.waitForFunction(
    async () =>
      (await window.execute({ request: { action: "preferences" } }))[
        "discover:hideOwned"
      ] === false,
  );
  assert.equal(cli("settings", "get", "discover:hideOwned"), false);
  assert.equal(cli("catalog").version, rev);
});
