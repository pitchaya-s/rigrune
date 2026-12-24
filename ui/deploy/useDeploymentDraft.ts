import { useEffect, useState } from "react";
import { startReview, type Review } from "./reviews";
import { machineChoices, rowKey, type Row, type Station } from "./stations";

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
  /** Review everything staged, together with any `extra` rows. With `only`,
   * they take the place of what was staged. */
  async function preview(extra: Row[] = [], only = false) {
    const next: Record<string, Row> = only ? {} : { ...draft };
    for (const row of extra)
      next[rowKey(row.station.machine, row.target)] ??= row;
    if (extra.length) setDraft(next);
    const rows = Object.values(next);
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
            return await startReview(station, payload);
          } catch (e) {
            return {
              station,
              payload,
              plan: { review: "", changes: [], blocked: [String(e)] },
              asked: [],
              decisions: {},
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
