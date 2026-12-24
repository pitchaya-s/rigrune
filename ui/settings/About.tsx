import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  ArrowUpCircle,
  Check,
  Copy,
  ExternalLink,
  RefreshCw,
} from "lucide-react";
import { alert, cn, line, outline } from "../components/ui";
import { call, inApp, local } from "../lib/hosts";

type Release = {
  current: string;
  latest?: string;
  message?: string;
  command?: string | null;
};

const pages = [
  ["Documentation", "https://pitchaya-s.github.io/rigrune/"],
  ["What's new", "https://github.com/pitchaya-s/rigrune/releases"],
  [
    "Report a problem",
    "https://github.com/pitchaya-s/rigrune/issues/new/choose",
  ],
];

/** This version, and a check for a newer one that only runs when asked. */
export function About() {
  const [release, setRelease] = useState<Release>();
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState("");
  const [copied, setCopied] = useState(false);
  async function read(check: boolean) {
    setBusy(check);
    setProblem("");
    try {
      setRelease(await call<Release>(local, { action: "release", check }));
    } catch (e) {
      setProblem(String(e));
    } finally {
      setBusy(false);
    }
  }
  useEffect(() => void read(false), []);
  const newer = !!release?.latest && release.latest !== release.current;
  return (
    <>
      <div className={cn(line, "gap-4 border-b border-line py-3.5")}>
        <div>
          <div className="font-medium">RigRune {release?.current}</div>
          <p className="mt-1 mb-0" role="status">
            {busy
              ? "Checking crates.io…"
              : newer
                ? release.latest + " is available."
                : release?.latest
                  ? "This is the newest version."
                  : "RigRune only looks for updates when you ask."}
          </p>
        </div>
        <button
          className={outline}
          disabled={busy}
          onClick={() => void read(true)}
        >
          {busy ? <RefreshCw className="animate-spin" /> : <ArrowUpCircle />}
          Check for updates
        </button>
      </div>
      {problem && (
        <p role="alert" className={cn(alert, "mt-4")}>
          {problem}
        </p>
      )}
      {newer &&
        (release.command ? (
          <div className="mt-4">
            <p className="mt-0">Close RigRune, then run this in a terminal.</p>
            <div className={cn(line, "rounded-lg bg-bg py-1.5 pr-1.5 pl-3")}>
              <code className="min-w-0 select-all">{release.command}</code>
              <button
                className={cn(outline, "min-h-8")}
                onClick={() =>
                  void navigator.clipboard
                    ?.writeText(release.command!)
                    .then(() => setCopied(true))
                    .catch(() => {})
                }
              >
                {copied ? <Check /> : <Copy />}
                {copied ? "Copied" : "Copy"}
              </button>
            </div>
          </div>
        ) : (
          <p className="mt-4">
            Update it the way you installed it, with your package manager or the
            archive from the releases page.
          </p>
        ))}
      {pages.map(([title, url]) => (
        <a
          key={title}
          href={url}
          target="_blank"
          rel="noopener noreferrer"
          className={cn(
            line,
            "justify-between border-b border-line py-3.5 font-medium text-ink no-underline hover:text-accent [&_svg]:text-muted",
          )}
          onClick={(e) => {
            if (!inApp()) return;
            e.preventDefault();
            invoke("open_page", { url }).catch(() =>
              setProblem("Couldn't open your browser. Go to " + url),
            );
          }}
        >
          {title}
          <ExternalLink className="size-4" />
        </a>
      ))}
    </>
  );
}
