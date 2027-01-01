// Pictures of the Deploy page for the guides and the README. The library has
// made-up skills, and some that public projects choose, with what those say
// about themselves. Run after npm run build and cargo build.
import { desktop } from "../tests/desktop/fixture.mjs";
import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";
import choices from "../src/stack/choices.json" with { type: "json" };

const chosen = (...names) =>
  Object.fromEntries(
    names.map((name) => [
      name,
      choices.skills.find((skill) => skill.name === name).about,
    ]),
  );
const library = {
  Everyday: {
    "code-review":
      "Review a change the way a careful teammate would, tests first.",
    "commit-messages": "Write a commit message that says why.",
    debugging: "Find the cause of a bug before changing anything.",
    "release-notes":
      "Write release notes that start with what changes for people.",
  },
  "Frontend/Next.js": {
    "nextjs-data-fetching": "Fetch data on the server and stream the rest.",
    "nextjs-app-router":
      "Routing, layouts and loading states in the App Router.",
    "nextjs-caching": "Choose what to cache and when to refresh it.",
    "nextjs-images": "Serve images at the right size and format.",
    "nextjs-upgrade": "Move an app to the next major version step by step.",
  },
  "Frontend/Design": {
    ...chosen("frontend-design", "web-design-guidelines"),
    "landing-pages": "Lay out a landing page around one thing to do.",
  },
  "Frontend/React": {
    ...chosen("vercel-react-best-practices", "vercel-composition-patterns"),
    "react-components": "Split a page into components that are easy to change.",
    "react-effects": "Use effects only for what is outside React.",
    "react-forms": "Build forms with validation, errors and focus handling.",
    "react-performance": "Find needless renders and slow components.",
    "react-review": "Review React components for state, keys and effects.",
    "react-testing": "Test components the way people use them.",
  },
  "Frontend/Tailwind CSS": {
    "tailwind-design-tokens": "Keep colors, type and spacing in one theme.",
    "tailwind-responsive":
      "Lay out a page for phones first, then wider screens.",
    "tailwind-v4": "Set up Tailwind CSS 4 and move an older config to it.",
  },
  "Frontend/Accessibility": {
    "accessibility-audit": "Check a page with a keyboard and a screen reader.",
    "color-contrast": "Fix text and controls that are hard to see.",
  },
  "Backend/Go": {
    "go-errors": "Wrap and handle errors in Go.",
    "go-http-services": "Structure a small Go HTTP service.",
    "go-testing": "Table tests, fakes and benchmarks in Go.",
  },
  "Backend/Postgres": {
    "postgres-indexes": "Pick indexes from query plans.",
    "postgres-migrations": "Change a large table without locking it.",
    "postgres-schema": "Design tables, keys and constraints.",
  },
  "Backend/Prisma": {
    ...chosen("prisma-client-api", "prisma-orm-setup", "prisma-cli"),
    "prisma-migrations":
      "Change a Prisma schema and its migrations without losing data.",
    "prisma-queries": "Write Prisma queries that don't load too much.",
  },
  "Backend/Stripe": {
    ...chosen("stripe-best-practices", "upgrade-stripe"),
    "stripe-checkout": "Take payments with Stripe Checkout.",
    "stripe-subscriptions": "Plans, trials and upgrades with Stripe Billing.",
    "stripe-webhooks": "Handle Stripe webhooks once and in any order.",
  },
  "DevOps/Docker": {
    "docker-images": "Build small Docker images that cache well.",
    "docker-compose": "Run an app and its services together in development.",
  },
  "DevOps/GitHub Actions": {
    "actions-caching": "Cache dependencies in GitHub Actions.",
    "actions-debugging": "Find out why a workflow run failed.",
    "actions-security": "Pin actions and limit what a workflow can do.",
  },
  "Testing/Playwright": {
    "playwright-flaky-tests": "Wait for the page and not for a timer.",
    "playwright-page-objects":
      "Keep Playwright tests readable as pages change.",
  },
  "Testing/Vitest": {
    "vitest-mocks": "Mock modules, timers and requests in Vitest.",
    "vitest-setup": "Set up Vitest for a project that uses Vite.",
  },
  "Writing/Documentation": {
    "api-docs": "Document an API with examples that run.",
    tutorials: "Write a tutorial someone can finish.",
  },
};
const servers = {
  stripe: { type: "http", url: "https://mcp.stripe.com" },
  playwright: { command: "npx", args: ["@playwright/mcp@latest"] },
};
const groupOf = (name) =>
  ({ stripe: "Backend/Stripe", playwright: "Testing/Playwright" })[name] ??
  Object.keys(library).find((group) => name in library[group]);
const icons = {
  Everyday: "lucide:sun",
  Frontend: "lucide:panels-top-left",
  Backend: "lucide:server",
  DevOps: "lucide:container",
  Testing: "lucide:flask-conical",
  Writing: "lucide:pencil",
  "Frontend/Design": "lucide:pen-tool",
  "Frontend/Next.js": "nextdotjs",
  "Frontend/React": "react",
  "Frontend/Tailwind CSS": "tailwindcss",
  "Frontend/Accessibility": "lucide:accessibility",
  "Backend/Go": "go",
  "Backend/Postgres": "postgresql",
  "Backend/Prisma": "prisma",
  "Backend/Stripe": "stripe",
  "DevOps/Docker": "docker",
  "DevOps/GitHub Actions": "githubactions",
  "Testing/Playwright": "lucide:theater",
  "Testing/Vitest": "vitest",
  "Writing/Documentation": "lucide:book-open",
};
const files = {
  "code/storefront/package.json": JSON.stringify({
    dependencies: {
      next: "16",
      react: "19",
      "@prisma/client": "7",
      stripe: "20",
    },
    devDependencies: { tailwindcss: "4", "@playwright/test": "1" },
  }),
  "code/payments-api/go.mod":
    "module example.com/payments\n\ngo 1.26\n\nrequire github.com/stripe/stripe-go/v83 v83.0.0\nrequire github.com/jackc/pgx/v5 v5.7.0\n",
  "code/payments-api/Dockerfile": "FROM golang:1.26\n",
  "code/handbook/README.md": "# Handbook\n",
  "library/.mcp.json": JSON.stringify({ mcpServers: servers }),
};
for (const [group, skills] of Object.entries(library))
  for (const [name, about] of Object.entries(skills))
    files[`library/${group}/${name}/SKILL.md`] =
      `---\nname: ${name}\ndescription: ${about}\n---\n\n${about}\n`;

const cleanup = [];
const { left, page, click, go } = await desktop(
  { after: (f) => cleanup.push(f) },
  { machine: null, popular: true },
);
const { home, execute } = left;

function furnish() {
  for (const old of [".kiro", "project"])
    rmSync(`${home}/${old}`, { recursive: true });
  for (const [path, body] of Object.entries(files)) {
    mkdirSync(dirname(`${home}/${path}`), { recursive: true });
    writeFileSync(`${home}/${path}`, body);
  }
  const change = (edit) => {
    const { catalog, version, inventory } = execute({ action: "scan" });
    edit(catalog, inventory.items);
    execute({ action: "save", catalog, version });
  };
  change((catalog) => {
    catalog.sources = [
      ...Object.keys(library).map((group) => `${home}/library/${group}`),
      `${home}/library`,
    ];
    catalog.projects = ["handbook", "payments-api", "storefront"].map(
      (name) => `${home}/code/${name}`,
    );
  });
  change((catalog, items) => {
    catalog.groups = Object.keys(icons).sort();
    catalog.pinned = ["Everyday"];
    catalog.folder_icons = icons;
    catalog.labels = {};
    for (const { id, name } of items)
      if (groupOf(name))
        catalog.labels[id] = {
          groups: [groupOf(name)],
          tags: [],
          favorite: false,
        };
  });
  for (const [group, harness, project] of [
    ["Everyday", "Codex"],
    ["Everyday", "Claude Code"],
    ["Everyday", "Cursor"],
    ["Frontend/Next.js", "Codex", "storefront"],
    ["Frontend/Next.js", "Claude Code", "storefront"],
    ["Backend/Go", "Codex", "payments-api"],
    ["Backend/Postgres", "Codex", "payments-api"],
  ]) {
    const request = {
      action: "switch",
      target: {
        group,
        harness,
        project: project ? `${home}/code/${project}` : null,
      },
      enable: true,
    };
    execute({ ...request, review: execute(request).review });
  }
}

const main = page.locator("main:visible");
async function capture(name, clip) {
  await page.mouse.move(0, 0);
  await main.evaluate((el) => (el.scrollTop = 0));
  for (const colorScheme of ["light", "dark"]) {
    await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
    await page.waitForFunction(
      (theme) => document.documentElement.dataset.theme === theme,
      colorScheme,
    );
    await page.evaluate(() => document.fonts.ready);
    // Colors take a few frames to follow the theme.
    await page.waitForTimeout(200);
    await page.screenshot({
      clip,
      path: `docs/assets/${name}-${colorScheme}.png`,
      animations: "disabled",
    });
  }
  console.log(name);
}
const top = async (height) => ({ ...(await main.boundingBox()), height });

try {
  furnish();
  await page.setViewportSize({ width: 1320, height: 760 });
  await page.reload();
  await go("Deploy", "storefront");
  await click("Add Backend/Prisma");
  await page.addStyleTag({
    content:
      "body::after{content:'';position:fixed;inset:0;z-index:99999;border:1px solid var(--line);pointer-events:none}",
  });
  await capture("readme-suggest");

  await page.setViewportSize({ width: 1160, height: 860 });
  await click("Frontend/React");
  await capture("deploy", await top(860));
  await click("Clear all");
  const list = page.getByRole("region", { name: "Suggested for this project" });
  await page.setViewportSize({ width: 1160, height: 1200 });
  await main.evaluate((el) => (el.scrollTop = 0));
  const { y, height } = await list.boundingBox();
  await capture("suggest", await top(Math.ceil(y + height + 20)));

  // No harness is installed here, so say that some are.
  await page.evaluate(() => {
    const { invoke } = window.__TAURI_INTERNALS__;
    const names = ["Codex", "Claude Code", "Cursor"];
    window.__TAURI_INTERNALS__.invoke = async (cmd, params) => {
      const action = params?.request?.action;
      if (action === "models") return { models: [{ id: "gpt-6-luna" }] };
      const result = await invoke(cmd, params);
      if (action === "asking")
        result.harnesses = names.map((name) => ({
          name,
          effort: name === "Codex" ? "low" : null,
          efforts: name === "Cursor" ? undefined : ["low", "medium", "high"],
        }));
      return result;
    };
  });
  await click("Ask harness");
  const dialog = page.getByRole("dialog", { name: "Ask harness" });
  await dialog
    .getByLabel("What to look for")
    .fill("I want to add subscriptions with a free trial");
  await dialog.getByLabel("Model of Codex").click();
  await dialog.getByRole("option", { name: "gpt-6-luna" }).click();
  await dialog.getByRole("button", { name: "Ask Codex" }).focus();
  await capture("ask", await dialog.boundingBox());
  await click("Cancel");

  await page.setViewportSize({ width: 1320, height: 800 });
  await go("Deploy", "Everywhere");
  const legend = page.locator("main:visible .legend");
  await legend.waitFor();
  const end = await legend.boundingBox();
  await capture("grid", await top(Math.ceil(end.y + end.height + 24)));
} finally {
  for (const f of cleanup) await f();
}
