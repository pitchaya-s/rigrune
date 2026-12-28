// A project to suggest something for, and a library with a skill for most of
// what it uses, in the pictures for the guides and the README.
import { mkdirSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";

const skills = {
  "nextjs-guide": [
    "studio/web",
    41800,
    "Routing, data fetching and caching in the App Router. Use when you add or change a page.",
  ],
  "react-review": [
    "studio/web",
    96400,
    "Find needless renders and effects in React components. Use when you review a component.",
  ],
  "tailwind-patterns": [
    "studio/web",
    23100,
    "Layouts and variants with Tailwind CSS that hold up in dark mode and on small screens.",
  ],
  "stripe-payments": [
    "example/payments",
    58700,
    "Checkout, webhooks and refunds with Stripe. Use when code touches a payment.",
  ],
  "stripe-tax": [
    "example/payments",
    1900,
    "Tax rates and invoices with Stripe Tax.",
  ],
  "prisma-guide": [
    "example/data",
    17200,
    "Change a Prisma schema and its migrations without losing data.",
  ],
  "playwright-guide": [
    "studio/web",
    64900,
    "Write Playwright tests that wait for the page and not for a timer.",
  ],
  "docker-images": [
    "example/ops",
    12600,
    "Small Docker images that build fast and don't run as root.",
  ],
};

/** Write both, and say where the skills came from. That needs the network. */
export async function suggestions(page, { home, execute }) {
  const write = (path, body) => {
    mkdirSync(dirname(`${home}/${path}`), { recursive: true });
    writeFileSync(`${home}/${path}`, body);
  };
  for (const [name, [, , about]] of Object.entries(skills))
    write(
      `library/${name}/SKILL.md`,
      `---\nname: ${name}\ndescription: ${about}\n---\n`,
    );
  write(
    "code/storefront/package.json",
    JSON.stringify({
      name: "storefront",
      dependencies: {
        next: "16.1.0",
        react: "19.2.0",
        stripe: "20.1.0",
        "@prisma/client": "7.2.0",
        ioredis: "5.8.0",
        "@sentry/nextjs": "10.32.0",
      },
      devDependencies: { "@playwright/test": "1.57.0", tailwindcss: "4.1.0" },
    }),
  );
  write("code/storefront/Dockerfile", "FROM node:24-slim\n");
  write(
    "code/payments-api/go.mod",
    "module payments\n\nrequire (\n\tgithub.com/jackc/pgx/v5 v5.8.0\n\tgithub.com/stripe/stripe-go/v84 v84.1.0\n)\n",
  );
  write("code/payments-api/main.go", "package main\n");
  const { catalog, version } = execute({ action: "scan" });
  catalog.sources = [...catalog.sources, home + "/library"];
  const folders = ["storefront", "payments-api"].map(
    (n) => `${home}/code/${n}`,
  );
  catalog.projects = [...new Set([...catalog.projects, ...folders])];
  execute({ action: "save", catalog, version });
  await page.evaluate((skills) => {
    const invoke = window.__TAURI_INTERNALS__.invoke;
    window.__TAURI_INTERNALS__.invoke = async (cmd, params) => {
      const { request } = params;
      if (request?.action !== "suggest") return invoke(cmd, params);
      const report = await invoke(cmd, {
        ...params,
        request: { ...request, online: false },
      });
      for (const project of report.projects)
        for (const { items } of project.technologies)
          for (const item of items)
            [item.from, item.installs] = skills[item.name] ?? [null, null];
      return { ...report, waiting: 0 };
    };
  }, skills);
}
