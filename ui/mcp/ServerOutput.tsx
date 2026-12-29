import { cn } from "../components/ui";

/** Why a server failed, and its own words, which follow a blank line. */
export function told(failure: string) {
  const [reason, ...rest] = failure.replace(/^(Error: )+/, "").split("\n\n");
  return { reason, output: rest.join("\n\n") };
}

export function ServerOutput({
  children,
  className,
}: {
  children: string;
  className?: string;
}) {
  return (
    <pre
      tabIndex={0}
      aria-label="What the server wrote"
      className={cn(
        "mt-0 max-h-64 overflow-auto rounded-lg bg-bg px-3.25 py-2.5 font-mono text-xs leading-relaxed whitespace-pre-wrap wrap-anywhere",
        className,
      )}
    >
      {children}
    </pre>
  );
}
