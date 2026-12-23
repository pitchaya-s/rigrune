import { diffLines } from "diff";
import { useMemo, useState } from "react";
import { cn } from "./ui";

type Line = { sign: "+" | "−" | ""; text: string };
type Block = { lines: Line[]; unchanged: boolean };

// Unchanged lines kept around each change, and the shortest run worth hiding.
const context = 3;
const shortest = 4;

/** Undefined when the texts differ too much to line up quickly. */
export function diffBlocks(before: string, after: string) {
  const parts = diffLines(before, after, { timeout: 250, maxEditLength: 3000 });
  if (!parts) return;
  const result: Block[] = [];
  parts.forEach((part, i) => {
    const sign = part.added ? "+" : part.removed ? "−" : "";
    const lines = part.value
      .replace(/\n$/, "")
      .split("\n")
      .map((text): Line => ({ sign, text }));
    if (sign) return result.push({ lines, unchanged: false });
    const head = i === 0 ? 0 : context;
    const tail = i === parts.length - 1 ? 0 : context;
    if (lines.length < head + tail + shortest)
      return result.push({ lines, unchanged: false });
    if (head) result.push({ lines: lines.slice(0, head), unchanged: false });
    result.push({
      lines: lines.slice(head, lines.length - tail),
      unchanged: true,
    });
    if (tail) result.push({ lines: lines.slice(-tail), unchanged: false });
  });
  return result;
}

function Rows({ lines }: { lines: Line[] }) {
  return lines.map(({ sign, text }, i) => (
    <div
      key={i}
      className={cn(
        "grid grid-cols-[18px_minmax(0,1fr)] px-2.5",
        sign === "+" && "bg-added-bg text-added",
        sign === "−" && "bg-removed-bg text-removed",
      )}
    >
      <span className="select-none" aria-hidden="true">
        {sign}
      </span>
      <span className="wrap-anywhere whitespace-pre-wrap">
        {sign && (
          <span className="sr-only">
            {sign === "+" ? "Added: " : "Removed: "}
          </span>
        )}
        {text || " "}
      </span>
    </div>
  ));
}

export function DiffLines({
  blocks,
  className,
}: {
  blocks: Block[];
  className?: string;
}) {
  const [open, setOpen] = useState<number[]>([]);
  return (
    <div
      className={cn("font-mono text-xs leading-[1.65] text-ink", className)}
      role="group"
      aria-label="Differences"
    >
      {blocks.map((block, i) =>
        block.unchanged && !open.includes(i) ? (
          <button
            key={i}
            type="button"
            className="my-0.5 min-h-0 w-full justify-start rounded-none bg-bg px-2.5 py-0.5 font-sans text-xs font-medium text-muted hover:text-ink"
            onClick={() => setOpen([...open, i])}
          >
            Show {block.lines.length} unchanged lines
          </button>
        ) : (
          <Rows key={i} lines={block.lines} />
        ),
      )}
    </div>
  );
}

/** Lines that change between two texts, with long unchanged runs folded. */
export function Diff({
  before,
  after,
  className,
}: {
  before: string;
  after: string;
  className?: string;
}) {
  const blocks = useMemo(() => diffBlocks(before, after), [before, after]);
  return blocks ? (
    <DiffLines blocks={blocks} className={className} />
  ) : (
    <p className="m-0 px-2.5 py-2">
      These versions differ too much to compare here.
    </p>
  );
}
