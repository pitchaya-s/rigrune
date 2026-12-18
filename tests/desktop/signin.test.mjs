import test from "node:test";
import assert from "node:assert/strict";
import { mkdirSync, writeFileSync, existsSync } from "node:fs";
import { join } from "node:path";
import { desktop, chooseOption } from "./fixture.mjs";

function harness(home, tool, script) {
  const dir = join(home, ".local/bin");
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, tool), "#!/bin/sh\n" + script, { mode: 0o700 });
}

test("Claude sign-in sends the pasted code only to the selected machine", async (t) => {
  const { left, right, page, click } = await desktop(t);
  harness(
    right.home,
    "claude",
    `
 if [ "$2" = status ]; then
   if [ -e "$HOME/approved" ]; then echo '{"loggedIn":true,"email":"remote@example.test"}'
   else echo '{"loggedIn":false}'; fi
   exit
 fi
 [ "$*" = "auth login" ] || exit 2
 echo https://claude.ai/oauth/authorize?demo
 read -r answer
 [ "$answer" = 'sample#state' ] || exit 3
 echo done > "$HOME/approved"
 `,
  );
  await click("Usage & accounts");
  await click("Accounts");
  await chooseOption(page, "Machine scope", "lab");
  await click("Add account");
  const dialog = page.getByRole("dialog");
  await dialog.getByRole("button", { name: "Claude Code" }).click();
  await dialog.getByText("On lab", { exact: true }).waitFor();
  await click("Continue");
  await dialog.getByLabel("Authorization code").fill("sample#state");
  assert.equal(
    await dialog.getByRole("link").getAttribute("href"),
    "https://claude.ai/oauth/authorize?demo",
  );
  await click("Continue");
  await dialog.waitFor({ state: "hidden" });
  assert.ok(existsSync(join(right.home, "approved")));
  assert.ok(!existsSync(join(left.home, "approved")));
  assert.ok(
    !(await page.evaluate(() => JSON.stringify(localStorage))).includes(
      "sample#state",
    ),
  );
});

test("device login shows a code, and cancellation stops the CLI", async (t) => {
  const { left, page, click } = await desktop(t);
  harness(
    left.home,
    "codex",
    `
 [ "$*" = "login --device-auth" ] || exit 2
 echo "https://auth.openai.com/codex/device" >&2
 echo ABCD-23456 >&2
 read -r ignored
 exit 1
 `,
  );
  await click("Usage & accounts");
  await click("Accounts");
  await click("Add account");
  const dialog = page.getByRole("dialog");
  await dialog.getByRole("button", { name: "Codex" }).click();
  await click("Continue");
  await dialog.getByText("ABCD-23456").waitFor();
  assert.equal(await dialog.locator("input").count(), 0);
  await click("Cancel");
  await dialog.waitFor({ state: "hidden" });
});

test("cancelling a parked Claude login restores the previous sign-in", async (t) => {
  const { left } = await desktop(t);
  const { readFileSync } = await import("node:fs");
  const name = "first@example.test";
  harness(
    left.home,
    "claude",
    `
 if [ "$2" = status ]; then
   echo '{"loggedIn":true,"email":"first@example.test"}'
   exit
 fi
 echo https://claude.ai/oauth/authorize?demo
 read -r ignored
 exit 1
 `,
  );
  mkdirSync(join(left.home, ".claude"), { recursive: true });
  const file = join(left.home, ".claude/.credentials.json");
  const profile = join(left.home, ".claude.json");
  const account = {
    claudeAiOauth: { fixture: true },
    mcpOAuth: { shared: true },
  };
  writeFileSync(file, JSON.stringify(account), { mode: 0o600 });
  writeFileSync(
    profile,
    JSON.stringify({ oauthAccount: { emailAddress: name } }),
  );
  const start = { action: "signin", provider: "Claude Code" };
  const { session } = left.execute({
    ...start,
    operation: "park",
    email: name,
  });
  assert.deepEqual(JSON.parse(readFileSync(file)), {
    mcpOAuth: { shared: true },
  });
  left.execute({ ...start, operation: "cancel", session });
  const result = left.execute({ ...start, operation: "poll", session });
  assert.equal(result.error, "Sign-in cancelled");
  assert.deepEqual(JSON.parse(readFileSync(file)), account);
  assert.equal(
    JSON.parse(readFileSync(profile)).oauthAccount.emailAddress,
    name,
  );
});
