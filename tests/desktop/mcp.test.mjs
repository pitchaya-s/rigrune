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
  const dialog = page.getByRole("dialog");
  await row("private").click();
  assert.equal(
    await dialog.getByRole("button", { name: /Shared globally/ }).isDisabled(),
    true,
  );
  assert.doesNotMatch(await dialog.innerText(), /secret-canary/);
  await dialog
    .getByRole("button", { name: "Close", exact: true })
    .first()
    .click();
  await row("context7").click();
  await dialog.getByRole("button", { name: /Shared per project/ }).click();
  await dialog.getByLabel("Idle timeout in seconds").fill("60");
  await click("Review changes");
  await dialog.getByText(/tools only/).waitFor();
  const deployed = () =>
    readFileSync(join(left.home, ".codex/config.toml"), "utf8");
  const before = deployed();
  assert.doesNotMatch(before, /connect/);
  await click("Apply changes");
  await row("context7").getByText("Shared per project").waitFor();
  assert.match(deployed(), /connect/);
  assert.equal(readFileSync(file, "utf8"), original);
  await row("context7").click();
  assert.equal(
    await dialog.getByLabel("Idle timeout in seconds").inputValue(),
    "60",
  );
  await dialog.getByRole("button", { name: /Dedicated/ }).click();
  await click("Review changes");
  await click("Apply changes");
  await row("context7").getByText("Dedicated").waitFor();
  assert.equal(deployed(), before);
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
  await page.getByText(/1 shared process · 2 clients/).waitFor();
  await page.getByRole("row").filter({ hasText: "Running" }).click();
  const dialog = page.getByRole("dialog");
  await dialog.getByText(/Gemini CLI, Cursor/).waitFor();
  const status = () => left.execute({ action: "mcpstatus" });
  const pid = status()[0].pid;
  await click("Restart");
  assert.equal(status()[0].pid, pid);
  await click("Disconnect and restart");
  await dialog.getByText("No clients", { exact: false }).waitFor();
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
  const dialog = page.getByRole("dialog");
  const row = page.getByRole("row").filter({ hasText: "docs" });
  await page.getByRole("button", { name: /With matches/ }).click();
  await row.getByText("1 match").click();
  await dialog.getByRole("checkbox", { name: /lookup/ }).check();
  await click("Review consolidation");
  await click("Apply changes");
  await row.getByText("2 entries").waitFor();
  await page
    .getByRole("searchbox", { name: "Search MCP servers" })
    .fill("lookup");
  await row.click();
  await click("Diagnostics");
  await dialog.getByRole("button", { name: "Test connection" }).waitFor();
  assert.equal(existsSync(marker), false);
  await dialog.getByRole("combobox", { name: /Working directory/ }).click();
  await page.getByRole("option", { name: /project/ }).click();
  await click("Test connection");
  await dialog.getByText("search_docs").waitFor();
  assert.equal(readFileSync(marker, "utf8"), left.project);
  await click("Sharing");
  await dialog.getByRole("button", { name: /Dedicated/ }).click();
  await click("Review changes");
  await click("Apply changes");
  await page
    .getByRole("row")
    .filter({ hasText: "lookup" })
    .getByText("Dedicated")
    .waitFor();
});
