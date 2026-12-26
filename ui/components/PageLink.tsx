import { invoke } from "@tauri-apps/api/core";
import { ExternalLink } from "lucide-react";
import type { ReactNode } from "react";
import { inApp } from "../lib/hosts";

/** A link to a website, which opens in the browser. */
export function PageLink({
  url,
  className,
  failed,
  children,
}: {
  url: string;
  className?: string;
  failed: (problem: string) => void;
  children: ReactNode;
}) {
  return (
    <a
      href={url}
      target="_blank"
      rel="noopener noreferrer"
      className={className}
      onClick={(e) => {
        if (!inApp()) return;
        e.preventDefault();
        invoke("open_page", { url }).catch(() =>
          failed("Couldn't open your browser. Go to " + url),
        );
      }}
    >
      {children}
      <ExternalLink className="size-4" />
    </a>
  );
}
