import { mkdirSync, utimesSync, writeFileSync } from "node:fs";

const samples = [
  [
    "storefront",
    "commit-rules",
    "Commit rules",
    "feedback",
    "Conventional commits with a scope, one change each",
    "Write commits as `fix(cart): keep the coupon after a refresh`, with one change in each.\n\n**Why:** the changelog is built from these lines.\n\n**How to apply:** split a broad change before committing. See [[release-steps]].",
    2,
  ],
  [
    "storefront",
    "local-ports",
    "Local ports",
    "reference",
    "3000 is the storefront, 4000 the API, 5433 Postgres",
    "The storefront runs on 3000, the API on 4000 and Postgres on 5433, because another Postgres already uses 5432.",
    9,
  ],
  [
    "storefront",
    "release-steps",
    "Release steps",
    "project",
    "Run the smoke test on staging before tagging",
    "Run `make smoke` against staging, then tag. The deploy starts from the tag.",
    16,
  ],
  [
    "payments-api",
    "retry-policy",
    "Webhook retries",
    "project",
    "Webhooks retry for three days, so handlers check the event ID",
    "Webhooks retry for three days. Every handler checks the event ID first.",
    1,
  ],
  [
    "payments-api",
    "test-cards",
    "Test cards",
    "reference",
    "Which card numbers decline or ask for 3-D Secure",
    "4000 0000 0000 9995 declines. 4000 0027 6000 3184 asks for 3-D Secure.",
    23,
  ],
  [
    "payments-api",
    "plain-errors",
    "Plain error messages",
    "feedback",
    "Say what to do next, not which exception was thrown",
    "An error message says what someone can do next. The exception goes in the log.",
    5,
  ],
];

const dashed = (path) => path.replace(/[^A-Za-z0-9]/g, "-");

/** What Claude Code remembers about two projects in `folder`. */
export function notes(home, folder) {
  const indexes = {};
  for (const [project, name, title, type, about, text, days] of samples) {
    const path = `${folder}/${project}`;
    mkdirSync(path, { recursive: true });
    const memory = `${home}/.claude/projects/${dashed(path)}/memory`;
    mkdirSync(memory, { recursive: true });
    const file = `${memory}/${name}.md`;
    writeFileSync(
      file,
      `---\nname: ${name}\ndescription: ${about}\nmetadata:\n  type: ${type}\n---\n\n${text}\n`,
    );
    const changed = new Date(Date.now() - days * 86400000);
    utimesSync(file, changed, changed);
    indexes[memory] =
      (indexes[memory] ?? "") + `- [${title}](${name}.md) — ${about}\n`;
  }
  for (const [memory, text] of Object.entries(indexes))
    writeFileSync(`${memory}/MEMORY.md`, text);
}

/** Show the sample home as somebody's, not as the temporary folder it is in. */
export const settle = (page, home) =>
  page.evaluate((name) => {
    const texts = document.createTreeWalker(
      document.body,
      NodeFilter.SHOW_TEXT,
    );
    while (texts.nextNode())
      if (texts.currentNode.data.includes(name))
        texts.currentNode.data = texts.currentNode.data.replace(
          name,
          "-home-sam",
        );
  }, dashed(home));
