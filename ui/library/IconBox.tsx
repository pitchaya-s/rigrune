import { FileText, Blocks, Server } from "lucide-react";
import type { Resource } from "../lib/types";
import { cn } from "../components/ui";

const tones: Record<string, string> = {
  Skill: "bg-skill-bg text-skill",
  MCP: "bg-mint text-green",
};

export function IconBox({ r, className }: { r: Resource; className?: string }) {
  return (
    <span
      className={cn(
        "inline-grid size-8 flex-none place-items-center rounded-lg",
        tones[r.kind] ?? "bg-file-bg text-file",
        className,
      )}
    >
      {r.kind === "Skill" ? (
        <Blocks />
      ) : r.kind === "MCP" ? (
        <Server />
      ) : (
        <FileText />
      )}
    </span>
  );
}
