// Refresh the default model prices used for usage cost estimates.
//
// Reads LiteLLM's public price list (MIT licensed) and keeps chat models from
// the providers whose harnesses RigRune reads. Prices are stored in USD per
// million tokens. People can override any model in Budgets; their rates win.
//
//   node scripts/update-prices.mjs            # download the current list
//   node scripts/update-prices.mjs list.json  # use a file you downloaded
import { readFileSync, writeFileSync } from "node:fs";

const SOURCE =
  "https://raw.githubusercontent.com/BerriAI/litellm/main/model_prices_and_context_window.json";
const PROVIDERS = new Set(["anthropic", "openai", "gemini", "xai"]);
const OUTPUT = new URL("../ui/usage/model-prices.json", import.meta.url);

const raw = process.argv[2]
  ? readFileSync(process.argv[2], "utf8")
  : await fetch(SOURCE).then((r) => {
      if (!r.ok) throw new Error(`Download failed: ${r.status}`);
      return r.text();
    });
const list = JSON.parse(raw);
const perMillion = (v) =>
  typeof v === "number" && Number.isFinite(v) && v >= 0
    ? Math.round(v * 1e6 * 1e4) / 1e4
    : undefined;

const models = {};
for (const [name, entry] of Object.entries(list)) {
  if (!entry || typeof entry !== "object") continue;
  if (!PROVIDERS.has(entry.litellm_provider) || entry.mode !== "chat") continue;
  // Keep bare model IDs, the form harness logs record.
  const id = name.replace(/^(gemini|xai)\//, "");
  if (!/^[a-z0-9][a-z0-9.:_-]*$/i.test(id) || id.includes("/")) continue;
  const input = perMillion(entry.input_cost_per_token);
  const output = perMillion(entry.output_cost_per_token);
  if (!input || !output) continue;
  const cached = perMillion(entry.cache_read_input_token_cost) ?? input;
  // What it costs to write to the cache, and to keep it there for an hour.
  const written = perMillion(entry.cache_creation_input_token_cost);
  const hour = perMillion(entry.cache_creation_input_token_cost_above_1hr);
  models[id.toLowerCase()] = {
    input,
    output,
    cached,
    ...(written && written !== input && { written }),
    ...(hour && { written_hour: hour }),
  };
}
const sorted = Object.fromEntries(
  Object.entries(models).sort(([a], [b]) => a.localeCompare(b)),
);
const snapshot = {
  source: "LiteLLM model_prices_and_context_window.json (MIT)",
  updated: new Date().toISOString().slice(0, 10),
  models: sorted,
};
writeFileSync(OUTPUT, JSON.stringify(snapshot, null, 1) + "\n");
console.log(
  `${Object.keys(sorted).length} models written to ${OUTPUT.pathname}`,
);
