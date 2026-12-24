import { mkdirSync, writeFileSync } from "node:fs";

// Harness, project, title, days ago, and what both sides said in turn.
const samples = [
  [
    "Claude Code",
    "storefront",
    "Checkout coupon bug",
    0,
    [
      "The coupon disappears when someone refreshes the checkout page. Can you find out why?",
      "The coupon only lives in the page's state, so a refresh drops it. The cart itself survives because it is saved in the session.\n\nThere are two ways to keep it:\n\n1. **Save it with the cart.** One more field in the session, and the total is right on every page.\n2. **Put it in the address.** Easy to share, but people can also edit it.\n\nI would save it with the cart.",
      "Save it with the cart. Add a test for the refresh.",
      "Done. `applyCoupon` now writes the code to the session, and the checkout page reads it from there.\n\n| File | Change |\n| --- | --- |\n| `cart/session.ts` | Keeps the coupon code |\n| `checkout/Summary.tsx` | Reads the coupon from the session |\n| `checkout/refresh.test.ts` | Applies a coupon, refreshes, compares the total |\n\nAll 42 checkout tests pass.",
    ],
  ],
  [
    "Codex",
    "payments-api",
    "Webhook retries charge twice",
    1,
    [
      "A customer was charged twice after a webhook retry. The coupon was also counted twice.",
      "The handler starts over when the provider sends the same event again. I'll save each event ID and skip the ones that are already there.",
    ],
  ],
  [
    "GitHub Copilot",
    "storefront",
    "Move coupon codes to the admin page",
    3,
    [
      "Marketing wants to create coupon codes without a deploy. Where should that go?",
      "The admin page already has a form for shipping rates. A coupon form can work the same way, with a code, a discount and an end date.",
    ],
  ],
  [
    "Gemini CLI",
    "storefront",
    "Write alt text for the product photos",
    4,
    [
      "Write alt text for the product photos in public/products",
      "I wrote alt text for 28 photos. Three show the same mug from another side, so their texts name the side.",
    ],
  ],
  [
    "Claude Code",
    "payments-api",
    "Slow invoice search",
    6,
    [
      "Searching invoices takes four seconds for big customers.",
      "The query reads every invoice of the customer and filters them afterwards. An index on customer and date brings it down to 30 ms on the staging copy.",
    ],
  ],
  [
    "Codex",
    "storefront",
    "Upgrade to React 19",
    8,
    [
      "Upgrade the storefront to React 19",
      "The upgrade is done. Two components used `defaultProps`, which React 19 ignores, so I moved those values into their parameters.",
    ],
  ],
  [
    "Claude Code",
    "design-system",
    "Contrast of disabled buttons",
    12,
    [
      "Are our disabled buttons readable enough?",
      "The text has a contrast of 2.9 to 1 in the light theme. Guidelines leave disabled controls out, but people still read them.",
    ],
  ],
];

const write = (path, lines) => {
  mkdirSync(path.slice(0, path.lastIndexOf("/")), { recursive: true });
  writeFileSync(path, lines.map((line) => JSON.stringify(line)).join("\n"));
};

/** What people and agents said in three projects in `folder`. */
export function sessions(home, folder) {
  samples.forEach(([harness, project, title, days, said], n) => {
    const cwd = `${folder}/${project}`;
    mkdirSync(cwd, { recursive: true });
    const id = `5e55${n}a10-0000-4000-8000-00000000000${n}`;
    const start = Date.now() - days * 86400000 - 3600000;
    const messages = said.map((text, i) => ({
      mine: i % 2 === 0,
      text,
      timestamp: new Date(start + i * 240000).toISOString(),
    }));
    if (harness === "Claude Code")
      write(`${home}/.claude/projects/${project}/${id}.jsonl`, [
        ...messages.map(({ mine, text, timestamp }) => {
          const role = mine ? "user" : "assistant";
          const content = mine ? text : [{ type: "text", text }];
          return { type: role, timestamp, cwd, message: { role, content } };
        }),
        { type: "ai-title", aiTitle: title },
      ]);
    else if (harness === "Codex") {
      write(`${home}/.codex/sessions/2026/01/01/rollout-${id}.jsonl`, [
        { type: "session_meta", payload: { id, cwd, source: "cli" } },
        ...messages.map(({ mine, text, timestamp }) => ({
          type: "event_msg",
          timestamp,
          payload: {
            type: mine ? "user_message" : "agent_message",
            message: text,
          },
        })),
      ]);
      writeFileSync(
        `${home}/.codex/session_index.jsonl`,
        JSON.stringify({ id, thread_name: title }) + "\n",
        { flag: "a" },
      );
    } else if (harness === "GitHub Copilot") {
      const state = `${home}/.copilot/session-state/${id}`;
      write(`${state}/events.jsonl`, [
        { type: "session.start", data: { context: { cwd } } },
        ...messages.map(({ mine, text, timestamp }) => ({
          type: mine ? "user.message" : "assistant.message",
          timestamp,
          data: { content: text },
        })),
      ]);
      writeFileSync(`${state}/workspace.yaml`, `name: ${title}\n`);
    } else {
      const tmp = `${home}/.gemini/tmp/${project}`;
      mkdirSync(`${tmp}/chats`, { recursive: true });
      writeFileSync(`${tmp}/.project_root`, cwd);
      writeFileSync(
        `${tmp}/chats/session-${id}.json`,
        JSON.stringify({
          sessionId: id,
          messages: messages.map(({ mine, text, timestamp }) => ({
            type: mine ? "user" : "gemini",
            timestamp,
            content: text,
          })),
        }),
      );
    }
  });
}
