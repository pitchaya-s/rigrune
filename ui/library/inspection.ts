import type { Resource } from "../lib/types";

export function hasConfigEntry(kind: Resource["kind"]) {
  return kind === "MCP" || kind === "Hook";
}

export function inspectLabel(kind: Resource["kind"]) {
  return hasConfigEntry(kind) ? "Inspect config" : "Inspect file";
}
