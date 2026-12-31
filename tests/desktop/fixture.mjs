import { chromium } from "playwright-core";
import { execFileSync, spawn } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { createRequire } from "node:module";
import { gunzipSync } from "node:zlib";

function library(home) {
  const project = join(home, "project");
  const skill = join(home, ".kiro/skills/alpha");
  mkdirSync(project, { recursive: true });
  mkdirSync(skill, { recursive: true });
  const edit = (body) => writeFileSync(join(skill, "SKILL.md"), body);
  edit("Example");
  const run = (command, input, env) =>
    execFileSync(resolve("target/debug/rigrune"), [command], {
      env: { HOME: home, XDG_DATA_HOME: join(home, "data"), ...env },
      input: JSON.stringify(input),
      maxBuffer: 16 * 1024 * 1024,
    });
  const execute = (request) =>
    JSON.parse(
      run(
        "request",
        request,
        /^mcp(doctor|try)$/.test(request.action) && {
          PATH: dirname(process.execPath),
        },
      ),
    );
  // Like the app, one process stays and answers with what changed since `base`.
  let station;
  const answer = async (request, base) => {
    if (/^(mcp|preferences|setpreferences|external)/.test(request.action))
      return execute(request);
    station ??= stay(home);
    const reply = await station.ask(request, base ?? "");
    if (reply.error) throw Error("Error: " + reply.error);
    return reply.result;
  };
  // Keep the tests offline.
  execute({
    action: "setpreferences",
    changes: { "suggestions:update": false },
  });
  const { catalog, version } = execute({ action: "scan" });
  catalog.projects = [project];
  catalog.groups = ["Review"];
  catalog.labels[skill] = { groups: ["Review"], tags: [], favorite: false };
  execute({ action: "save", catalog, version });
  const close = () => station?.close();
  return { execute, answer, close, edit, project, home };
}

/** RigRune as it waits for the next request over SSH. */
function stay(home) {
  const child = spawn(resolve("target/debug/rigrune"), ["serve-stdio"], {
    env: { HOME: home, XDG_DATA_HOME: join(home, "data") },
    stdio: ["pipe", "pipe", "inherit"],
  });
  const waiting = [];
  let data = Buffer.alloc(0);
  child.stdout.on("data", (more) => {
    data = Buffer.concat([data, more]);
    while (data.length >= 8) {
      const end = 8 + Number(data.readBigUInt64BE());
      if (data.length < end) break;
      waiting.shift()(JSON.parse(gunzipSync(data.subarray(8, end))));
      data = data.subarray(end);
    }
  });
  const send = (fields) =>
    new Promise((done) => {
      waiting.push(done);
      const frame = { protocol: 2, more: true, ...fields };
      child.stdin.write(JSON.stringify(frame) + "\n");
    });
  const first = send({ request: { action: "scan" }, base: "" });
  return {
    ask: async (request, base) =>
      send({ identity: (await first).identity, request, base }),
    close: () => child.kill(),
  };
}

// Run the built UI against two real CLI libraries. Replace only the desktop
// bridge, so a missing acknowledgement is deterministic and needs no SSH server.
export async function desktop(t, { machine = "lab", popular = false } = {}) {
  const root = mkdtempSync(join(tmpdir(), "rigrune-"));
  let browser;
  const libraries = [];
  t.after(async () => {
    await browser?.close();
    for (const library of libraries) library.close();
    rmSync(root, { recursive: true, force: true });
  });
  const left = library(join(root, "left"));
  const right = library(join(root, "right"));
  libraries.push(left, right);
  browser = await chromium.launch({
    executablePath: process.env.CHROME || chromium.executablePath(),
  });

  const page = await browser.newPage();
  page.setDefaultTimeout(10000);
  // Machine setup would open SSH connections. Record it and answer as a
  // reachable machine that already runs RigRune.
  const setups = [];
  await page.exposeFunction("execute", async ({ request, host, base }) => {
    if (request.action === "machine") {
      setups.push(request);
      const identity = "a".repeat(64);
      if (request.operation === "probe") {
        const host = request.address.split("@").pop().split(":")[0];
        return {
          alias: request.name || host,
          address: request.address,
          fingerprint: null,
          keyType: null,
          installed: true,
          version: "1.0.0",
          current: "1.0.0",
          install: "cargo install rigrune",
        };
      }
      if (request.operation === "pair")
        return { alias: request.name || "paired-box", identity };
      if (request.operation === "connect")
        return { alias: request.alias, identity };
      return {};
    }
    // Discover loads both registries on entry. Keep desktop tests offline.
    if (request.action === "search") {
      if (request.source) return { source: request.source, results: [] };
      return {
        results: request.mcp
          ? [
              { name: "context7", url: "https://context7.example/mcp" },
              { name: "figma", url: "https://figma.example/mcp" },
            ]
          : [{ name: "react-testing", repo: "tests/skills", installs: 321 }],
      };
    }
    const data = await (host ? right : left).answer(request, base);
    // What public projects choose changes with the table in src/stack.
    if (request.action === "suggest" && !popular)
      for (const place of [...data.projects, data.everywhere])
        place.absent = [];
    if (host && request.action === "batch" && request.review)
      throw Error("Dropped response");
    return host ? { ...data, identity: "a".repeat(64) } : data;
  });
  await page.addInitScript((alias) => {
    localStorage.setItem(
      "machines",
      JSON.stringify(alias ? [{ alias, identity: "a".repeat(64) }] : []),
    );
    window.__TAURI_INTERNALS__ = {
      invoke: (_, params) => window.execute(params),
    };
  }, machine);
  await page.route("**/*", (route) => {
    const { origin, pathname } = new URL(route.request().url());
    if (
      origin !== "http://localhost:4321" ||
      !/^\/(assets\/[\w.-]+)?$/.test(pathname)
    )
      return route.abort();
    return route.fulfill({
      path: join("dist", pathname === "/" ? "index.html" : pathname),
    });
  });
  await page.goto("http://localhost:4321/");
  await page.locator("main [draggable=true]").first().waitFor();
  await page.addScriptTag({
    path: createRequire(import.meta.url).resolve("axe-core/axe.min.js"),
  });
  const click = (name) =>
    page.getByRole("button", { name, exact: true }).click();
  /** Opens an area in the strip, then a place in its sidebar. */
  const go = async (area, place) => {
    await page
      .getByRole("navigation", { name: "Main navigation" })
      .getByRole("button", { name: area, exact: true })
      .click();
    if (!place) return;
    const name = place.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    await page
      .getByRole("navigation", { name: area, exact: true })
      .getByRole("button", { name: new RegExp(`^${name}( .*)?$`) })
      .first()
      .click();
  };
  /** Opens the deployment grid with every collection in it. */
  const grid = async () => {
    await go("Deploy", "Everywhere");
    await click("Display");
    await page
      .getByRole("menuitemcheckbox", { name: "Only deployed collections" })
      .click();
    await page.keyboard.press("Escape");
  };
  return { left, right, page, click, go, grid, setups };
}

export async function chooseOption(page, label, option) {
  await page.getByRole("combobox", { name: label, exact: true }).click();
  await page.getByRole("option", { name: option, exact: true }).click();
}
