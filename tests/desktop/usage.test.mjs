import { mkdirSync, utimesSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import test from "node:test";
import assert from "node:assert/strict";
import { desktop, chooseOption } from "./fixture.mjs";

test("usage separates account actions, machine scope, token categories and pricing", async (t) => {
  const { page, click } = await desktop(t);
  await page.evaluate(() => {
    const invoke = window.__TAURI_INTERNALS__.invoke;
    window.actions = [];
    window.checks = [];
    window.__TAURI_INTERNALS__.invoke = async (cmd, params) => {
      const r = params.request;
      if (["usage", "accounts"].includes(r.action)) window.checks.push(r);
      if (r.action === "accounts")
        return {
          accounts: [
            { tool: "Antigravity", name: "me@example.test", connected: true },
            {
              tool: "Gemini CLI",
              name: "me@example.test",
              sharesAntigravityAccount: !params.host,
            },
            {
              tool: "Codex",
              name: "sample@example.test",
              plan: "Plus",
              connected: true,
              limits: [
                { minutes: 300, percent: 85, reset: Date.now() / 1000 + 3600 },
              ],
            },
            {
              tool: "GitHub CLI",
              connected: true,
              name: "sample",
            },
            {
              tool: "GitHub Copilot",
              name: "octo",
              connected: true,
              limits: [
                { label: "Plan", percent: 25, detail: "50 / 200 AI credits" },
              ],
            },
            {
              tool: "OpenCode",
              providers: ["OpenAI", "Google"],
              sharesCodexAccount: !params.host,
            },
          ],
        };
      if (r.action === "usage")
        return {
          rows: [
            {
              day: new Date().toISOString().slice(0, 10),
              tool: "Codex",
              project: "studio",
              session: "A",
              model: "example",
              tokens: {
                input: 1000000,
                output: 100000,
                cached: 200000,
                reasoning: 20000,
                cost: 0,
              },
            },
          ],
        };
      if (r.action === "accountaction") {
        window.actions.push(r);
        return {};
      }
      return invoke(cmd, params);
    };
  });
  await click("Usage & accounts");
  await page.getByText("1.1M", { exact: true }).first().waitFor();
  assert.equal(
    await page.getByRole("button", { name: "Overview", exact: true }).count(),
    0,
  );
  await page
    .getByRole("button", { name: "Usage", exact: true, pressed: true })
    .waitFor();
  for (const name of ["Daily tokens", "By harness", "Token breakdown"])
    await page.getByRole("heading", { name, exact: true }).waitFor();

  await chooseOption(page, "Harness filter", "Cursor");
  await page.getByText(/No synced Cursor usage found/).waitFor();
  await chooseOption(page, "Harness filter", "All harnesses");
  await click("Budgets");
  await page.getByLabel("Budget in USD").fill("1");
  await page.getByLabel("example input").fill("2");
  await page.getByLabel("example cached").fill("0.5");
  await page.getByLabel("example output").fill("3");
  await page.getByText("$2.00 / $1.00").waitFor();
  await click("Usage");
  await chooseOption(page, "Group by", "Project");
  await page.getByRole("cell", { name: "studio" }).waitFor();
  await chooseOption(page, "Machine scope", "All machines");
  await page.getByRole("cell", { name: "2,200,000" }).waitFor();
  await click("Accounts");
  await page.getByText("85% used").first().waitFor();
  await page
    .getByRole("heading", { name: "OpenAI Plus", exact: true })
    .first()
    .waitFor();
  assert.equal(await page.getByText("GitHub CLI", { exact: true }).count(), 0);
  await page
    .getByText(/50 \/ 200 AI credits/)
    .first()
    .waitFor();
  const accounts = page.getByRole("list", { name: "Accounts" });
  assert.equal(
    await accounts
      .getByRole("button", { name: /Sign in|Sign out|Manage accounts/ })
      .count(),
    0,
  );
  const agy = accounts
    .getByRole("listitem")
    .filter({ has: page.getByRole("img", { name: "Antigravity" }) });
  assert.equal(await agy.count(), 1);
  assert.equal(
    await accounts.getByRole("heading", { name: "OpenAI Plus" }).count(),
    1,
  );
  await accounts
    .getByText("On this computer and lab", { exact: true })
    .first()
    .waitFor();
  assert.equal(await agy.getByRole("img", { name: "Gemini CLI" }).count(), 0);
  await agy.getByText("Active in", { exact: true }).first().waitFor();
  assert.equal(
    await accounts
      .getByRole("heading", { name: "Google", exact: true })
      .count(),
    2,
  );
  const account = accounts
    .getByRole("listitem")
    .filter({ has: page.getByRole("img", { name: "OpenCode" }) });
  await account.getByRole("button", { name: "Edit account label" }).click();
  assert.equal(
    await account.getByRole("textbox").inputValue(),
    "sample@example.test",
  );
  await account.getByRole("textbox").fill("Personal");
  await account.getByRole("button", { name: "Save" }).click();
  await account.getByText("Personal", { exact: true }).waitFor();
  await account.getByRole("button", { name: "Edit account label" }).click();
  assert.equal(await account.getByText("sample@example.test").count(), 0);
  await account.getByRole("textbox").fill("Discard this");
  await account.getByRole("button", { name: "Cancel" }).click();
  await account.getByText("Personal", { exact: true }).waitFor();
  assert.equal(
    await accounts
      .getByRole("heading", { name: /OpenCode|Unlinked providers/ })
      .count(),
    0,
  );
  assert.equal(
    await accounts.getByText("OpenCode", { exact: true }).count(),
    0,
  );
  await chooseOption(page, "Machine scope", "lab");
  await accounts.getByText("Personal", { exact: true }).waitFor();
  assert.equal(await accounts.getByText("On this computer and lab").count(), 0);
  await chooseOption(page, "Machine scope", "This computer");
  await account.getByText("Personal", { exact: true }).waitFor();
  await chooseOption(page, "Machine scope", "All machines");
  await accounts
    .getByText("On this computer and lab", { exact: true })
    .first()
    .waitFor();
  assert.equal(
    await accounts.getByText("85% used", { exact: true }).count(),
    1,
  );
  const search = page.getByRole("searchbox", { name: "Search accounts" });
  await search.fill("personal");
  assert.equal(await accounts.getByRole("listitem").count(), 1);
  await search.fill("nonexistent");
  await page.getByText("No accounts match these filters.").waitFor();
  await click("Clear filters");
  await chooseOption(page, "Account harness", "OpenCode");
  assert.equal(await accounts.getByRole("listitem").count(), 1);
  await click("Clear filters");
  await chooseOption(page, "Account status", "With quota");
  await chooseOption(page, "Sort accounts", "Highest usage");
  await accounts.getByRole("listitem").first().getByText("85% used").waitFor();
  await click("Clear filters");
  const details = page.getByRole("switch", { name: "Show harness details" });
  await details.click();
  assert.equal(await search.count(), 0);
  const boxes = page.getByRole("list", { name: "Harness details" });
  const gemini = boxes
    .getByRole("listitem")
    .filter({ has: page.getByRole("heading", { name: "Gemini CLI" }) });
  await gemini.getByRole("heading", { name: "Google" }).waitFor();
  assert.equal(await gemini.getByText("Active", { exact: true }).count(), 0);
  for (const name of ["Codex", "OpenCode", "Antigravity"]) {
    await boxes
      .getByRole("listitem")
      .filter({ has: page.getByRole("heading", { name, exact: true }) })
      .getByText("Active", { exact: true })
      .waitFor();
  }
  assert.doesNotMatch(
    await gemini.innerText(),
    /Migrated|managed in Antigravity/,
  );
  await boxes.getByText("Personal", { exact: true }).first().waitFor();
  assert.equal(await boxes.getByText("Personal", { exact: true }).count(), 2);
  await details.click();
  await account.getByText("Personal", { exact: true }).waitFor();
  assert.equal(
    await accounts.getByText("This computer", { exact: true }).count(),
    0,
  );
  await account.getByRole("button", { name: "Edit account label" }).click();
  await account.getByRole("textbox").fill("");
  await account.getByRole("button", { name: "Save" }).click();
  await account.getByText("sample@example.test", { exact: true }).waitFor();
  await details.click();
  await chooseOption(page, "Switch machine", "lab");
  const signIns = page.getByRole("list", { name: "Harness details" });
  await signIns.waitFor();
  assert.equal(await signIns.getByRole("button").count(), 0);
  await chooseOption(page, "Switch machine", "This computer");
  const row = page
    .getByRole("listitem")
    .filter({ has: page.getByRole("heading", { name: "OpenCode" }) })
    .filter({ has: page.getByRole("button", { name: "Sign out" }) });
  await row.getByRole("button", { name: "Sign out" }).click();
  await page.getByText("Sign out of OpenCode", { exact: true }).waitFor();
  await click("Cancel");
  await row.getByText("sample@example.test", { exact: true }).waitFor();
  await row.getByText("Google", { exact: true }).waitFor();
  assert.doesNotMatch(
    await row.textContent(),
    /free models|example-free|provider balance|Select a provider|Quota unavailable/,
  );
  await boxes
    .getByRole("listitem")
    .filter({ has: page.getByRole("heading", { name: "GitHub Copilot" }) })
    .getByRole("button", { name: "Manage accounts", exact: true })
    .click();
  await click("Cancel");
  assert.deepEqual(await page.evaluate(() => window.actions), []);
  await boxes
    .getByRole("listitem")
    .filter({ has: page.getByRole("heading", { name: "GitHub Copilot" }) })
    .getByRole("button", { name: "Manage accounts", exact: true })
    .click();
  await click("Open terminal");
  await page.waitForFunction(() => window.actions.length === 1);
  assert.deepEqual(await page.evaluate(() => window.actions), [
    {
      action: "accountaction",
      provider: "GitHub Copilot",
      operation: "manage",
    },
  ]);
  await click("Settings");
  await click("Harnesses");
  await page.getByRole("switch", { name: "Codex", exact: true }).click();
  await page
    .getByRole("switch", { name: "GitHub Copilot", exact: true })
    .click();
  await click("Back");
  await page.getByText("OpenAI", { exact: true }).first().waitFor();
  assert.equal(
    await page.getByRole("heading", { name: /Codex|GitHub Copilot/ }).count(),
    0,
  );
  await click("Usage");
  await page.getByText(/No recorded usage/).waitFor();
  assert.equal(await page.getByText(/quota window used/).count(), 0);
  const checks = await page.evaluate(() => window.checks.slice(-4));
  for (const check of checks) {
    assert.ok(check.harnesses.length > 0);
    assert.ok(!check.harnesses.includes("Codex"));
    assert.ok(!check.harnesses.includes("GitHub Copilot"));
  }
});

test("long usage windows include old logs and preserve daily breakdowns", async (t) => {
  const { left, page, click } = await desktop(t);
  const dir = join(left.home, ".codex/sessions");
  mkdirSync(dir, { recursive: true });
  const now = Date.now();
  const day = (ago) =>
    new Date(now - ago * 86400000).toISOString().slice(0, 10);
  for (const ago of [0, 89, 90, 364, 365]) {
    const file = join(dir, ago + ".jsonl");
    writeFileSync(
      file,
      JSON.stringify({
        timestamp: day(ago),
        type: "event_msg",
        payload: {
          type: "token_count",
          info: { total_token_usage: { input_tokens: 100 } },
        },
      }),
    );
    const modified = new Date(day(ago));
    utimesSync(file, modified, modified);
  }
  await click("Usage & accounts");
  await page.getByText("Daily tokens").waitFor();
  await chooseOption(page, "Group by", "Day");
  const cells = () => page.locator("tbody tr td:first-child").allTextContents();
  for (const [count, offsets] of [
    [90, [0, 89]],
    [180, [0, 89, 90]],
    [365, [0, 89, 90, 364]],
    [7, [0]],
  ]) {
    await chooseOption(page, "Date range", "Last " + count + " days");
    await page
      .getByText(count === 7 ? "Daily tokens" : "Weekly tokens")
      .waitFor();
    assert.deepEqual((await cells()).sort(), offsets.map(day).sort());
  }

  await chooseOption(page, "Date range", "Custom days");
  const count = page.getByLabel("Last N days");
  await count.fill("367");
  assert.equal(await count.evaluate((el) => el.validity.rangeOverflow), true);
  await count.fill("366");
  await click("Apply range");
  await page.getByRole("cell", { name: day(365) }).waitFor();
  assert.equal((await cells()).length, 5);
  await count.fill("91");
  await click("Apply range");
  assert.deepEqual((await cells()).sort(), [90, 89, 0].map(day));
  await chooseOption(page, "Date range", "Custom dates");
  const start = page.getByLabel("Start date");
  const end = page.getByLabel("End date");
  await start.fill(day(90));
  await end.fill(day(91));
  assert.equal(await end.evaluate((el) => el.validity.rangeUnderflow), true);
  await end.fill(day(89));
  await click("Apply range");
  assert.deepEqual((await cells()).sort(), [day(90), day(89)]);
  await start.fill(day(89));
  await click("Apply range");
  assert.deepEqual(await cells(), [day(89)]);
  await chooseOption(page, "Date range", "Year to date");
  assert.deepEqual(
    (await cells()).sort(),
    [365, 364, 90, 89, 0]
      .map(day)
      .filter((d) => d.slice(0, 4) === day(0).slice(0, 4)),
  );
});
