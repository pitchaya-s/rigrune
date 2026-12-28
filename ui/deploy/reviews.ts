import { useRef, useState } from "react";
import { call } from "../lib/hosts";
import type { Conflict, Decision, Plan, Target } from "../lib/types";
import type { promote } from "../memory/notes";
import type { cleanup } from "../library/cleanable";
import type { setConfig } from "./sharedConfig";
import type { setRules } from "./rules";
import type { Choice, Station } from "./stations";
import type { Arranged } from "./suggestions";

/** Answers by conflict. A conflict keeps its answer after it is resolved. */
export type Decisions = Record<string, Decision>;
type Payload =
  | {
      action: "batch";
      rows: Choice[];
      version: number;
      /** Projects that get a collection of their own first. */
      projects?: Arranged[];
    }
  | {
      action: "switch" | "refresh";
      target: Target;
      adopt: boolean;
      exclude: string[];
      enable?: boolean;
      minutes?: number | null;
    }
  | ReturnType<typeof setConfig>
  | ReturnType<typeof setRules>
  | ReturnType<typeof cleanup>
  | ReturnType<typeof promote>;
export type Review = {
  station: Station;
  payload: Payload;
  plan: Plan;
  /** Every conflict asked about so far, so an answer can still change. */
  asked: Conflict[];
  decisions: Decisions;
};

const targetKey = ({ group, harness, project }: Target) =>
  JSON.stringify([group, harness, project]);
export const conflictKey = ({ target, key }: Conflict) =>
  targetKey(target) + key;
export const undecided = ({ asked, decisions }: Review) =>
  asked.filter((c) => !decisions[conflictKey(c)]).length;
/** Problems that need a change elsewhere, without the open questions. */
export const problems = ({ plan }: Review) =>
  plan.blocked.filter(
    (text) => !plan.conflicts?.some((c) => text.endsWith(c.message)),
  );
export const ready = (review: Review) =>
  !review.plan.blocked.length && !undecided(review);

function answered(payload: Payload, asked: Conflict[], decisions: Decisions) {
  // These never leave anything to choose.
  if (
    payload.action === "config" ||
    payload.action === "permissions" ||
    payload.action === "memory" ||
    payload.action === "cleanup"
  )
    return payload;
  const existing = (target: Target) =>
    Object.fromEntries(
      asked
        .filter((c) => targetKey(c.target) === targetKey(target))
        .map((c) => [c.key, decisions[conflictKey(c)]]),
    );
  return payload.action === "batch"
    ? {
        ...payload,
        rows: payload.rows.map((row) => ({
          ...row,
          existing: existing(row.target),
        })),
      }
    : { ...payload, existing: existing(payload.target) };
}

export async function startReview(
  station: Station,
  payload: Payload,
): Promise<Review> {
  const plan = await call<Plan>(station.machine, payload);
  return {
    station,
    payload,
    plan,
    asked: plan.conflicts ?? [],
    decisions: {},
  };
}

/** Save answers, and check the plan again once nothing is left to choose. */
export function useAnswers(replace: (next: Review) => void) {
  const [checking, setChecking] = useState(0);
  const latest = useRef(new Map<Station, number>());
  async function choose(review: Review, decisions: Decisions) {
    const { station, asked } = review;
    const turn = (latest.current.get(station) ?? 0) + 1;
    latest.current.set(station, turn);
    const next = { ...review, decisions };
    replace(next);
    if (undecided(next)) return;
    const payload = answered(review.payload, asked, decisions);
    let plan: Plan;
    setChecking((n) => n + 1);
    try {
      plan = await call<Plan>(station.machine, payload);
    } catch (e) {
      plan = { changes: [], blocked: [String(e)], review: "" };
    } finally {
      setChecking((n) => n - 1);
    }
    if (latest.current.get(station) !== turn) return;
    // Taking one version can uncover another conflict behind it.
    const known = new Set(asked.map(conflictKey));
    const found = (plan.conflicts ?? []).filter(
      (c) => !known.has(conflictKey(c)),
    );
    replace({ ...next, payload, plan, asked: [...asked, ...found] });
  }
  return { choose, checking: checking > 0 };
}
