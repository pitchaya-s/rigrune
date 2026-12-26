import test from "node:test";
import assert from "node:assert/strict";
import { desktop, chooseOption } from "./fixture.mjs";

test("native switches verify the default account and stay in harness details", async (t) => {
  const { page, click } = await desktop(t);
  await page.evaluate(() => {
    const invoke = window.__TAURI_INTERNALS__.invoke;
    window.actions = [];
    window.names = {
      Codex: "personal@example.test",
      "Claude Code": "original@example.test",
    };
    const account = (tool) => ({
      tool,
      name: window.names[tool],
      connected: true,
      actions: ["login", "logout"],
    });
    window.__TAURI_INTERNALS__.invoke = async (cmd, params) => {
      const r = params.request;
      if (r.action === "usage") return { rows: [] };
      if (r.action === "accounts")
        return {
          accounts: [
            account("Codex"),
            account("Claude Code"),
            {
              tool: "OpenCode",
              providers: ["Google"],
              actions: ["login", "logout"],
            },
            {
              tool: "GitHub Copilot",
              connected: true,
              name: window.octo ?? "octo",
              actions: ["manage"],
            },
          ],
        };
      if (r.action === "accountaction") {
        if (r.operation === "identity") return account(r.provider);
        window.actions.push(r);
        return {};
      }
      return invoke(cmd, params);
    };
  });
  await click("Usage & accounts");
  await click("Accounts");
  const dialog = page.getByRole("dialog");
  const accounts = page.getByRole("list", { name: "Accounts" });
  await click("Add account");
  await dialog.getByRole("button", { name: "Codex", exact: true }).click();
  await click("Open terminal");
  await click("Refresh accounts");
  await dialog.getByText(/hasn’t confirmed/).waitFor();
  await page.evaluate(() => {
    window.names.Codex = "work@example.test";
    window.names["Claude Code"] = "other@example.test";
  });
  await accounts.getByText("work@example.test").waitFor();
  await accounts.getByText("personal@example.test").waitFor();
  assert.equal(
    await accounts
      .getByRole("button", { name: /Switch to|Account options/ })
      .count(),
    0,
  );
  await page.getByRole("switch", { name: "Show harness details" }).click();
  const details = page.getByRole("list", { name: "Harness details" });
  const row = (name) =>
    details
      .getByRole("listitem")
      .filter({ has: page.getByRole("heading", { name, exact: true }) });
  await row("Codex").getByRole("button", { name: "Switch to" }).click();
  await click("Open terminal");
  await click("Refresh accounts");
  await dialog.getByText(/hasn’t confirmed/).waitFor();
  await page.evaluate(() => {
    window.names.Codex = "personal@example.test";
  });
  await click("Refresh accounts");
  await row("Codex").getByText("Active", { exact: true }).waitFor();
  await click("Account options for work@example.test");
  await click("Forget account");
  await click("Forget");
  await details.getByText("work@example.test").waitFor({ state: "hidden" });
  await row("Claude Code").getByRole("button", { name: "Switch to" }).click();
  await click("Open terminal");
  await page.evaluate(() => {
    window.names["Claude Code"] = "original@example.test";
  });
  await click("Refresh accounts");
  await page.evaluate(() => {
    window.octo = "other";
  });
  await click("Refresh");
  await details.getByText("other", { exact: true }).waitFor();
  await details
    .getByRole("listitem")
    .filter({ hasText: "octo" })
    .getByRole("button", { name: "Switch to" })
    .click();
  await dialog.getByText(/\/user/).waitFor();
  await click("Open terminal");
  await click("Refresh accounts");
  await dialog.getByText(/hasn’t confirmed/).waitFor();
  await page.evaluate(() => {
    window.octo = "octo";
  });
  await click("Refresh accounts");
  await details
    .getByRole("listitem")
    .filter({ hasText: "octo" })
    .getByText("Active", { exact: true })
    .waitFor();
  await page.getByTitle("Change Google account").click();
  await click("Open terminal");
  await click("Refresh accounts");
  await chooseOption(page, "Switch machine", "lab");
  await page.getByText("Manage sign-ins directly on lab.").waitFor();
  assert.equal(
    await page.getByRole("button", { name: "Add account" }).count(),
    0,
  );
  assert.equal(
    await page
      .getByRole("list", { name: "Harness details" })
      .getByRole("button")
      .count(),
    0,
  );
  const actions = await page.evaluate(() => window.actions);
  assert.deepEqual(
    actions.map((a) => [a.provider, a.operation]),
    [
      ["Codex", "login"],
      ["Codex", "login"],
      ["Claude Code", "login"],
      ["GitHub Copilot", "manage"],
      ["OpenCode", "login"],
    ],
  );
  assert.equal(actions[2].email, "original@example.test");
  assert.ok(actions.every((a) => !("profile" in a)));
  assert.equal(actions.at(-1).service, "google");
  assert.equal(actions.at(-1).provider, "OpenCode");
});

test("save a sign-in and switch it back without a terminal or another login", async (t) => {
  const { page, click } = await desktop(t);
  await page.evaluate(() => {
    const invoke = window.__TAURI_INTERNALS__.invoke;
    window.actions = [];
    let active = "home@example.test",
      saved;
    const account = () => ({
      tool: "Codex",
      name: active,
      connected: true,
      canPark: true,
      actions: ["login", "logout"],
      savedAccounts: saved ? [{ name: saved, plan: "Plus" }] : [],
    });
    window.__TAURI_INTERNALS__.invoke = async (cmd, params) => {
      const r = params.request;
      if (r.action === "usage") return { rows: [] };
      if (r.action === "accounts") return { accounts: [account()] };
      if (r.action === "accountaction") {
        if (r.operation === "identity") return account();
        window.actions.push(r);
        if (r.operation === "park-login") {
          saved = active;
          active = "work@example.test";
        } else if (r.operation === "activate") {
          [active, saved] = [saved, active];
        } else throw new Error("Unexpected action");
        return {};
      }
      return invoke(cmd, params);
    };
  });
  await click("Usage & accounts");
  await click("Accounts");
  const modal = page.getByRole("dialog");
  await click("Add account");
  await modal.getByRole("button", { name: "Codex" }).click();
  await click("Save and sign in");
  await click("Refresh accounts");
  const list = page.getByRole("list", { name: "Accounts" });
  await list.getByText("work@example.test").waitFor();
  await list.getByText(/Saved Codex sign-in/).waitFor();
  assert.equal(
    await list.getByRole("button", { name: "Switch to" }).count(),
    0,
  );
  await page.getByRole("switch", { name: "Show harness details" }).click();
  await click("Switch to");
  await click("Cancel");
  assert.equal(await page.evaluate(() => window.actions.length), 1);
  await click("Switch to");
  await modal.getByRole("button", { name: "Switch", exact: true }).click();
  await page
    .getByText("Codex is now signed in as home@example.test.")
    .waitFor();
  await page
    .getByRole("list", { name: "Harness details" })
    .getByText("Active", { exact: true })
    .waitFor();
  assert.deepEqual(
    await page.evaluate(() => window.actions),
    ["park-login", "activate"].map((operation) => ({
      action: "accountaction",
      provider: "Codex",
      operation,
      email: "home@example.test",
    })),
  );
});

test("Kilo Gateway identity stays separate from provider logins", async (t) => {
  const { page, click } = await desktop(t);
  await page.evaluate(() => {
    const invoke = window.__TAURI_INTERNALS__.invoke;
    window.__TAURI_INTERNALS__.invoke = async (cmd, params) => {
      if (params.request.action === "usage") return { rows: [] };
      if (params.request.action === "accounts")
        return {
          accounts: [
            { tool: "Codex", connected: true, name: "codex@example.test" },
            {
              tool: "Kilo Code",
              connected: true,
              name: "gateway@example.test",
              method: "Kilo Gateway",
              sharesCodexAccount: true,
              providers: ["OpenAI", "GitHub Copilot"],
            },
            {
              tool: "OpenCode",
              providers: ["Google"],
              providerEmails: { Google: ["plugin@example.test"] },
            },
          ],
        };
      return invoke(cmd, params);
    };
  });
  await click("Usage & accounts");
  await click("Accounts");
  const list = page.getByRole("list", { name: "Accounts" });
  await list.getByText("gateway@example.test").waitFor();
  await list
    .getByRole("listitem")
    .filter({ hasText: "codex@example.test" })
    .getByRole("img", { name: "Kilo Code" })
    .waitFor();
  assert.equal(await list.getByText(/plugin@example/).count(), 0);
  await page.getByRole("switch", { name: "Show harness details" }).click();
  const details = page.getByRole("list", { name: "Harness details" });
  await details.getByText("Gateway signed in").waitFor();
  await details.getByText(/Saved plugin@example.test/).waitFor();
  await details.getByRole("button", { name: "Change account" }).click();
  await page
    .getByRole("dialog", { name: "Change Kilo Code provider account" })
    .waitFor();
  await click("Cancel");
});

test("a saved reset is used once, after a warning, and shows up afterwards", async (t) => {
  const { page, click } = await desktop(t);
  await page.evaluate(() => {
    const invoke = window.__TAURI_INTERNALS__.invoke;
    const now = Date.now() / 1000;
    window.sent = [];
    let left = 2;
    window.__TAURI_INTERNALS__.invoke = async (cmd, params) => {
      const r = params.request;
      if (r.action === "usage") return { rows: [] };
      if (r.action === "resets")
        return {
          rows: [
            {
              tool: "Codex",
              account: "",
              kind: "early",
              at: now - 9e4,
              early: 3 * 86400,
              limits: [{ minutes: 10080, unused: 34 }, { minutes: 300 }],
            },
            {
              tool: "Codex",
              account: "other@example.test",
              kind: "due",
              at: now - 18e4,
              limits: [{ minutes: 10080, unused: 7 }],
            },
          ],
        };
      if (r.action === "accounts")
        return {
          accounts: r.harnesses.includes("Codex")
            ? [
                {
                  tool: "Codex",
                  connected: true,
                  name: "me@example.test",
                  resets: { count: left, items: [{ expires: now + 86400 }] },
                  limits: [
                    {
                      minutes: 300,
                      percent: left === 2 ? 91 : 0,
                      reset: now + 5400,
                      runsOut: now + 1500,
                    },
                  ],
                },
              ]
            : [],
        };
      if (r.action === "accountaction") {
        window.sent.push(r);
        if (window.sent.length === 1) throw "Codex didn't confirm the reset.";
        left--;
        return { outcome: "reset", left };
      }
      return invoke(cmd, params);
    };
  });
  await click("Usage & accounts");
  await page.getByText(/Codex has 2 saved resets, the first expires/).waitFor();
  await click("Show accounts");
  await page.getByText(/Runs out in about 2\dm/).waitFor();
  await click("Reset history");
  await page.getByText("Weekly, 5-hour", { exact: true }).waitFor();
  await page.getByText("3d early", { exact: true }).waitFor();
  await page.getByText(/don’t name the account/).waitFor();
  assert.equal(await page.getByText("On time", { exact: true }).count(), 0);
  await click("Use reset…");
  const dialog = page.getByRole("dialog");
  await dialog.getByText("91% used").waitFor();
  const use = dialog.getByRole("button", { name: "Use reset", exact: true });
  await use.click();
  await dialog.getByText("Codex didn't confirm the reset.").waitFor();
  await use.click();
  await page
    .getByText("Your Codex limits are refilled. 1 saved reset is left.")
    .waitFor();
  await page.getByText(/^1 saved reset, expires/).waitFor();
  assert.deepEqual(
    await page.evaluate(() => window.sent),
    Array(2).fill({
      action: "accountaction",
      provider: "Codex",
      operation: "use-reset",
      email: "me@example.test",
    }),
  );
});
