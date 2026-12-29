import { useCallback, useEffect, useRef, useState } from "react";
import { isRescan } from "../lib/shortcuts";
import { areaOf, type Area, type Page } from "./navigation";

type SettingsPage = "appearance" | "sources" | "harnesses" | "projects";

// Keep visited workspaces mounted when opening settings or switching pages.
export function useNavigation({
  busy,
  ready,
  load,
  setProblem,
}: {
  busy: boolean;
  ready: boolean;
  load: () => Promise<void>;
  setProblem: (message: string) => void;
}) {
  const [page, setPage] = useState<Page>("library");
  const [visited, setVisited] = useState<Set<Page>>(new Set());
  // The page that each area showed last.
  const [latest, setLatest] = useState<Partial<Record<Area, Page>>>({});
  function changePage(next: Page) {
    setVisited((prev) => new Set(prev).add(next));
    setLatest((prev) => ({ ...prev, [areaOf(next)]: next }));
    setProblem("");
    setSettings(undefined);
    setPage(next);
  }
  const openArea = (area: Area) => changePage(latest[area] ?? area);
  const [settings, setSettings] = useState<SettingsPage>();
  const [finding, setFinding] = useState(false);
  const previousFocus = useRef<HTMLElement | null>(null);
  const showSettings = useCallback(
    (start: SettingsPage) => {
      previousFocus.current =
        document.activeElement instanceof HTMLElement
          ? document.activeElement
          : null;
      setProblem("");
      setSettings(start);
    },
    [setProblem],
  );
  const closeSettings = useCallback(() => {
    setSettings(undefined);
    setProblem("");
    // Skip it if the user has already moved on to another control.
    requestAnimationFrame(() => {
      const now = document.activeElement;
      if (!now || now === document.body)
        previousFocus.current?.focus({ preventScroll: true });
    });
  }, [setProblem]);
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.defaultPrevented || document.querySelector("dialog[open]")) return;
      if ((e.metaKey || e.ctrlKey) && e.key === "k") {
        e.preventDefault();
        if (ready && !busy) setFinding(true);
        return;
      }
      if (settings) {
        if (isRescan(e)) e.preventDefault();
        if (e.key === "Escape" && !busy) {
          closeSettings();
        }
        return;
      }
      if ((e.metaKey || e.ctrlKey) && e.key === ",") {
        e.preventDefault();
        if (ready && !busy) {
          showSettings("appearance");
        }
      }
      if ((e.metaKey || e.ctrlKey) && e.key === "f") {
        if (
          busy ||
          (e.target instanceof Element && e.target.closest(".cm-editor"))
        )
          return;
        const input = Array.from(
          document.querySelectorAll<HTMLInputElement>('input[type="search"]'),
        ).find((el) => el.getClientRects().length && !el.disabled);
        if (input) {
          e.preventDefault();
          input.focus();
        }
      }
      if (isRescan(e)) {
        e.preventDefault();
        if (!busy) void load();
      }
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [busy, ready, load, settings, showSettings, closeSettings]);
  return {
    page,
    changePage,
    openArea,
    visited,
    setVisited,
    settings,
    showSettings,
    closeSettings,
    finding,
    setFinding,
  };
}
