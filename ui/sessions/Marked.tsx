/** Text with the words of a search marked. */
export function Marked({ text, words }: { text: string; words: string[] }) {
  if (!words.length) return text;
  const escaped = words.map((word) => word.replace(/[^\p{L}\p{N}]/gu, "\\$&"));
  // Longer words first, so that a part of one doesn't cut it.
  escaped.sort((a, b) => b.length - a.length);
  const parts = text.split(new RegExp(`(${escaped.join("|")})`, "gi"));
  return parts.map((part, i) =>
    i % 2 ? (
      <mark key={i} className="rounded-xs bg-warn-bg text-warn">
        {part}
      </mark>
    ) : (
      part
    ),
  );
}
