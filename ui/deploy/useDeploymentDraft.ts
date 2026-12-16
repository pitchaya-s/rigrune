import { useEffect, useState } from "react";
import { call } from "../lib/hosts";
import { type Plan } from "../lib/types";
import { type Review } from "./DeploymentReview";
import { machineChoices, type Row, type Station } from "./stations";

export function useDeploymentDraft(
  stations: Station[],
  enabled: (h: string) => boolean,
  setBusy: (busy: boolean) => void,
) {
  const [draft, setDraft] = useState<Record<string, Row>>({});
  const [plans, setPlans] = useState<Review[]>();
  const [error, setError] = useState("");
  const rows = Object.values(draft);
  useEffect(() => {
    if (!rows.some((r) => !enabled(r.target.harness))) return;
    setDraft(
      Object.fromEntries(
        Object.entries(draft).filter(([, r]) => enabled(r.target.harness)),
      ),
    );
    setPlans(undefined);
    setError(
      "Staged changes for hidden harnesses were cleared. Review the remaining destinations.",
    );
  }, [enabled]);
  useEffect(() => {
    if (
      !plans &&
      rows.some(
        (r) =>
          !stations.some(
            (s) =>
              s.machine.alias === r.station.machine.alias &&
              s.data.version === r.station.data.version,
          ),
      )
    ) {
      setDraft({});
      setError("The library changed. Choose the destinations again.");
    }
  }, [stations, plans]);
  async function preview() {
    setBusy(true);
    setError("");
    try {
      const reviewed = await Promise.all(
        machineChoices(stations, rows).map(async ({ station, choices }) => {
          const payload = {
            action: "batch" as const,
            version: station.data.version,
            rows: choices,
          };
          try {
            const plan = await call<Plan>(station.machine, payload);
            return { station, payload, plan };
          } catch (e) {
            return {
              station,
              payload,
              plan: {
                review: "failed:" + station.machine.alias,
                changes: [],
                blocked: [String(e)],
              },
            };
          }
        }),
      );
      if (!reviewed.length)
        throw new Error(
          "Machine list changed. Choose your destinations again.",
        );
      setPlans(reviewed);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }
  function update(key: string, row?: Row) {
    const next = { ...draft };
    if (row) next[key] = row;
    else delete next[key];
    setDraft(next);
  }

  return { draft, setDraft, plans, setPlans, rows, preview, error, update };
}
