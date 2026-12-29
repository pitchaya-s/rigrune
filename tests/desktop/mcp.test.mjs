import { spawn } from "node:child_process";
import { once } from "node:events";
import test from "node:test";
import assert from "node:assert/strict";
import { mkdirSync, existsSync, writeFileSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { desktop } from "./fixture.mjs";

test("MCP sharing reviews managed entries and keeps sensitive definitions dedicated", async (t) => {
  const { left, page, click } = await desktop(t);
  const file = join(left.home, ".claude.json");
  const original = JSON.stringify({
    mcpServers: {
      context7: { command: "npx", args: ["-y", "@example/context7"] },
      private: { command: "example", env: { TOKEN: "secret-canary" } },
      remote: { type: "http", url: "https://example.test/mcp" },
    },
    userID: "account-canary",
  });
  writeFileSync(file, original);
  const { catalog, version } = left.execute({ action: "scan" });
  catalog.labels["mcp:" + file + "#context7"] = {
    favorite: false,
    tags: [],
    groups: ["Review"],
  };
  left.execute({ action: "save", catalog, version });
  const enable = {
    action: "switch",
    target: { group: "Review", project: null, harness: "Codex" },
    enable: true,
  };
  left.execute({ ...enable, review: left.execute(enable).review });
  await page.reload();
  await page
    .getByRole("navigation", { name: "Main navigation" })
    .getByRole("button", { name: "MCP servers" })
    .click();
  const row = (name) => page.getByRole("row").filter({ hasText: name });
  const pane = page.getByRole("complementary", { name: "MCP server details" });
  // Remote servers already run once, so there's nothing to share.
  await row("remote").click();
  await pane.getByText("https://example.test/mcp").waitFor();
  assert.equal(
    await pane.getByRole("button", { name: /Shared globally/ }).count(),
    0,
  );
  // A server's own entry opens without the rest of the private file.
  await row("private").click();
  assert.equal(
    await pane.getByRole("button", { name: /Shared globally/ }).isDisabled(),
    false,
  );
  await page.evaluate(() => {
    const invoke = window.__TAURI_INTERNALS__.invoke;
    window.__TAURI_INTERNALS__.invoke = (cmd, params) => {
      if (params.request.action !== "external") return invoke(cmd, params);
      window.externalId = params.request.id;
      return Promise.resolve();
    };
  });
  await click("More actions");
  await page.getByRole("menuitem", { name: "Open in external editor" }).click();
  assert.match(await page.evaluate(() => window.externalId), /#private$/);
  await click("Change resource icon");
  await page.getByLabel("Search icons").fill("React");
  await click("React");
  await pane.locator('[data-resource-icon="react"]').waitFor();
  await page.reload();
  await page
    .getByRole("navigation", { name: "Main navigation" })
    .getByRole("button", { name: "MCP servers" })
    .click();
  await row("private").click();
  await pane.locator('[data-resource-icon="react"]').waitFor();
  await click("Edit config");
  await pane
    .locator(".cm-content")
    .getByText(/secret-canary/)
    .waitFor();
  assert.doesNotMatch(await pane.innerText(), /account-canary|context7/);
  await click("Whole file");
  await pane.getByText(/private account state/).waitFor();
  assert.doesNotMatch(await pane.innerText(), /account-canary/);
  await pane
    .getByRole("button", { name: "Details panel", exact: true })
    .first()
    .click();
  await row("context7").click();
  await pane.getByRole("button", { name: /Shared per project/ }).click();
  await pane.getByLabel("Idle timeout in seconds").fill("60");
  await click("Review changes");
  await pane.getByText(/tools only/).waitFor();
  const deployed = () =>
    readFileSync(join(left.home, ".codex/config.toml"), "utf8");
  const before = deployed();
  assert.doesNotMatch(before, /connect/);
  await click("Apply changes");
  await row("context7").getByText("Shared per project").waitFor();
  assert.match(deployed(), /connect/);
  // The entry it was shared from connects too, and nothing else changes.
  const connected = JSON.parse(readFileSync(file, "utf8"));
  assert.match(JSON.stringify(connected.mcpServers.context7), /connect/);
  assert.equal(connected.userID, "account-canary");
  assert.equal(connected.mcpServers.private.command, "example");
  await row("context7").click();
  assert.equal(
    await pane.getByLabel("Idle timeout in seconds").inputValue(),
    "60",
  );
  await pane.getByRole("button", { name: /Dedicated/ }).click();
  await click("Review changes");
  await click("Apply changes");
  await row("context7").getByText("Dedicated").waitFor();
  assert.equal(deployed(), before);
  assert.equal(readFileSync(file, "utf8"), original);
});

test("MCP dashboard reports live shared clients and confirms a restart", async (t) => {
  const { left, page, click } = await desktop(t);
  const file = join(left.home, ".claude.json");
  const script = join(left.home, "server.mjs");
  writeFileSync(
    script,
    `
    import {createInterface} from "node:readline";
    for await(const line of createInterface({input:process.stdin})){
      const {id,method,params}=JSON.parse(line);
      if(method==="initialize") console.log(JSON.stringify({jsonrpc:"2.0",id,result:{
        protocolVersion:params.protocolVersion,serverInfo:{name:"lookup",version:"1"},capabilities:{tools:{}}
      }}));
    }
  `,
  );
  writeFileSync(
    file,
    JSON.stringify({
      mcpServers: { "docs-lookup": { command: "node", args: [script] } },
    }),
  );
  const id = "mcp:" + file + "#docs-lookup";
  const { catalog, version } = left.execute({ action: "scan" });
  catalog.labels[id] = { groups: ["Review"], tags: [], favorite: false };
  left.execute({ action: "save", catalog, version });
  const apply = (request) =>
    left.execute({ ...request, review: left.execute(request).review });
  apply({ action: "mcpmode", id, mode: "global", idle: 2 });
  for (const [harness, path] of [
    ["Gemini CLI", ".gemini/settings.json"],
    ["Cursor", ".cursor/mcp.json"],
  ]) {
    apply({
      action: "switch",
      target: { group: "Review", project: null, harness },
      enable: true,
    });
    const { command, args } = JSON.parse(
      readFileSync(join(left.home, path), "utf8"),
    ).mcpServers["docs-lookup"];
    const p = spawn(command, args, {
      env: {
        HOME: left.home,
        XDG_DATA_HOME: join(left.home, "data"),
        PATH: dirname(process.execPath),
      },
    });
    t.after(() => p.stdin.end());
    p.stdin.write(
      JSON.stringify({
        jsonrpc: "2.0",
        method: "initialize",
        id: 1,
        params: { protocolVersion: "2025-11-25" },
      }) + "\n",
    );
    await Promise.race([
      once(p.stdout, "data", { signal: AbortSignal.timeout(10000) }),
      once(p, "exit").then(() => {
        throw Error("MCP client exited before initialization");
      }),
    ]);
    p.stdin.write(
      JSON.stringify({ jsonrpc: "2.0", method: "notifications/initialized" }) +
        "\n",
    );
  }
  await page.reload();
  await page
    .getByRole("navigation", { name: "Main navigation" })
    .getByRole("button", { name: "MCP servers" })
    .click();
  await page.getByText(/1 shared process, 2 clients/).waitFor();
  await page.getByRole("row").filter({ hasText: "Running" }).click();
  const pane = page.getByRole("complementary", { name: "MCP server details" });
  await pane
    .getByRole("button", { name: "Restart" })
    .locator("..")
    .getByTitle("Gemini CLI, Cursor")
    .waitFor();
  const status = () => left.execute({ action: "mcpstatus" });
  const pid = status()[0].pid;
  await click("Restart");
  assert.equal(status()[0].pid, pid);
  await click("Disconnect and restart");
  await pane.getByText("No clients", { exact: false }).waitFor();
  assert.notEqual(status()[0].pid, pid);
});

test("Consolidate equivalent native servers, inspect their tools and separate again", async (t) => {
  const { left, page, click } = await desktop(t);
  const script = join(left.home, "server.mjs");
  const marker = join(left.home, "started");
  writeFileSync(
    script,
    `
    import {writeFileSync} from "node:fs";
    import {createInterface} from "node:readline";
    writeFileSync(process.env.HOME+"/started",process.cwd());
    for await(const line of createInterface({input:process.stdin})){
      const {id,method,params}=JSON.parse(line);
      if(method==="initialize")console.log(JSON.stringify({jsonrpc:"2.0",id,result:{protocolVersion:params.protocolVersion,serverInfo:{},capabilities:{tools:{}}}}));
      if(method==="tools/list")console.log(JSON.stringify({jsonrpc:"2.0",id,result:{tools:[{name:"search_docs"}]}}));
    }
  `,
  );
  const config = { command: "node", args: [script] };
  for (const [dir, file, name] of [
    [".cursor", "mcp.json", "docs"],
    [".gemini", "settings.json", "lookup"],
  ]) {
    mkdirSync(join(left.home, dir), { recursive: true });
    writeFileSync(
      join(left.home, dir, file),
      JSON.stringify({ mcpServers: { [name]: config } }),
    );
  }
  await page.reload();
  await page
    .getByRole("navigation", { name: "Main navigation" })
    .getByRole("button", { name: "MCP servers" })
    .click();
  const pane = page.getByRole("complementary", { name: "MCP server details" });
  const row = page.getByRole("row").filter({ hasText: "docs" });
  await page.getByRole("button", { name: /with matches/ }).click();
  await row.getByText("1 match").click();
  const divider = page.getByRole("separator", { name: "Resize MCP details" });
  const { x, y } = await divider.boundingBox();
  await page.mouse.move(x + 4, y + 100);
  await page.mouse.down();
  await page.mouse.move(page.viewportSize().width - 100, y + 100, { steps: 6 });
  await page.mouse.up();
  assert.equal((await pane.boundingBox()).width, 240);
  assert.equal(
    await pane.getByRole("group", { name: "Server details" }).count(),
    0,
  );
  await pane.getByRole("button", { name: "Edit config" }).waitFor();
  await pane.getByRole("heading", { name: "Diagnostics" }).waitFor();
  await pane.getByRole("heading", { name: "docs", exact: true }).waitFor();
  await pane.getByRole("heading", { name: "Sharing" }).waitFor();
  // Choosing a match suggests sharing, and sharing chooses the matches.
  const match = pane
    .getByRole("group", { name: "Entries" })
    .getByRole("checkbox", { name: /lookup/ });
  await match.check();
  await pane
    .getByRole("button", { name: "Shared per project", pressed: true })
    .waitFor();
  await pane.getByRole("button", { name: "Dedicated" }).click();
  assert.equal(await match.isChecked(), false);
  await pane.getByRole("button", { name: "Shared per project" }).click();
  assert.ok(await match.isChecked());
  assert.equal(
    await pane.evaluate((el) => el.scrollWidth > el.clientWidth),
    false,
  );
  await pane.getByLabel("Idle timeout in seconds").fill("65");
  await click("Edit config");
  await pane.locator(".cm-content").first().waitFor();
  await click("Back to details");
  assert.ok(await pane.getByRole("checkbox", { name: /lookup/ }).isChecked());
  assert.equal(
    await pane.getByLabel("Idle timeout in seconds").inputValue(),
    "65",
  );
  await click("Review changes");
  await click("Apply changes");
  await row.getByText("2 entries").waitFor();
  await page
    .getByRole("searchbox", { name: "Search MCP servers" })
    .fill("lookup");
  await row.click();
  assert.equal(
    await pane.getByLabel("Idle timeout in seconds").inputValue(),
    "65",
  );
  const deployments = pane.getByRole("group", { name: "Entries" });
  assert.equal(await deployments.getByText("Linked").count(), 1);
  assert.equal(
    await row.getByRole("button", { name: "Edit config for docs" }).count(),
    0,
  );
  assert.equal(await pane.getByTitle("More actions").count(), 0);
  await click("Edit config");
  await pane.getByRole("heading", { name: "Shared config of docs" }).waitFor();
  await pane.locator(".cm-content").waitFor();
  await click("Back to details");
  await pane.getByRole("button", { name: "Test connection" }).waitFor();
  assert.equal(existsSync(marker), false);
  await pane.getByRole("combobox", { name: /Working directory/ }).click();
  await page.getByRole("option", { name: /project/ }).click();
  await click("Test connection");
  await pane.getByText("search_docs").waitFor();
  assert.equal(readFileSync(marker, "utf8"), left.project);
  const linked = deployments.getByRole("checkbox", { name: /lookup/ });
  assert.ok(await linked.isChecked());
  await linked.uncheck();
  await click("Reset");
  assert.ok(await linked.isChecked());
  await linked.uncheck();
  await click("Review changes");
  await pane.getByText(/Unlink · lookup/).waitFor();
  const gemini = join(left.home, ".gemini/settings.json");
  assert.match(readFileSync(gemini, "utf8"), /connect/);
  await click("Apply changes");
  await page.getByRole("searchbox", { name: "Search MCP servers" }).fill("");
  await row.getByText("1 match").waitFor();
  assert.deepEqual(
    JSON.parse(readFileSync(gemini, "utf8")).mcpServers.lookup,
    config,
  );
  assert.match(
    readFileSync(join(left.home, ".cursor/mcp.json"), "utf8"),
    /connect/,
  );
  await row.click();
  assert.equal(await linked.isChecked(), false);
  await pane.getByRole("button", { name: /Dedicated/ }).click();
  await click("Review changes");
  await click("Apply changes");
  await page
    .getByRole("row")
    .filter({ hasText: "lookup" })
    .getByText("Dedicated")
    .waitFor();
});

test("deploying a server that doesn't start warns first", async (t) => {
  const { left, page, click } = await desktop(t);
  const file = join(left.home, ".claude.json");
  writeFileSync(file, '{"mcpServers":{"docs":{"command":"no-such-docs"}}}');
  const { catalog, version } = left.execute({ action: "scan" });
  const labels = { groups: ["Review"], tags: [], favorite: false };
  catalog.labels[`mcp:${file}#docs`] = labels;
  left.execute({ action: "save", catalog, version });
  await page.reload();
  await click("Deploy & sync");
  await click("Review · This computer · Home · Codex · Off");
  await click("Review 1 destination");
  await click("Apply changes");
  await page.getByText(/Can't run no-such-docs/).waitFor();
  const deployed = join(left.home, ".codex/config.toml");
  assert.equal(existsSync(deployed), false);
  // Going ahead is the default.
  await page.keyboard.press("Enter");
  await page.getByText(/^Applied \d changes/).waitFor();
  assert.match(readFileSync(deployed, "utf8"), /no-such-docs/);
});

test("server paths open the editor alongside the list and full screen preserves drafts", async (t) => {
  const { left, page, click } = await desktop(t);
  const file = join(left.home, ".cursor/mcp.json");
  mkdirSync(dirname(file), { recursive: true });
  const config = {
    mcpServers: { docs: { command: "lookup" }, search: { command: "search" } },
  };
  writeFileSync(file, JSON.stringify(config, null, 2));
  await page.setViewportSize({ width: 980, height: 650 });
  await page.reload();
  await page
    .getByRole("navigation", { name: "Main navigation" })
    .getByRole("button", { name: "MCP servers" })
    .click();
  const pane = page.getByRole("complementary", { name: "MCP server details" });
  await click("search");
  await pane.getByRole("heading", { name: "search" }).waitFor();
  await click("Edit config for docs");
  const editor = pane.locator(".cm-content");
  await editor.waitFor();
  // The editor opens on this server's entry alone.
  assert.match(await editor.innerText(), /lookup/);
  assert.doesNotMatch(await editor.innerText(), /search/);
  const table = await page.getByRole("table").boundingBox();
  assert.ok(table.x + table.width <= (await pane.boundingBox()).x);
  await editor.click();
  await page.keyboard.press("Control+a");
  config.mcpServers.docs.command = "lookup-v2";
  await page.keyboard.insertText(
    JSON.stringify({ docs: config.mcpServers.docs }, null, 2),
  );
  await pane.getByText("Unsaved changes").waitFor();
  await pane
    .getByRole("button", { name: "Details panel", disabled: true })
    .waitFor();
  await click("Full screen");
  assert.equal((await pane.boundingBox()).width, 980);
  await page.keyboard.press("Escape");
  await pane
    .getByRole("button", { name: "Full screen", exact: true })
    .waitFor();
  assert.match(await editor.innerText(), /lookup-v2/);
  await click("Review changes");
  await click("Save with backup");
  await pane.waitFor({ state: "hidden" });
  assert.deepEqual(JSON.parse(readFileSync(file, "utf8")), config);
});
