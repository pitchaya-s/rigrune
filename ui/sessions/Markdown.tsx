import type { ReactNode } from "react";
import { cn } from "../components/ui";
import { Marked } from "./Marked";

type Words = { words: string[] };

/** Code, bold and italic text and links inside a line. Everything else stays as it is. */
function Inline({ text, words }: { text: string } & Words) {
  const parts = text.split(
    /(`[^`\n]+`|\*\*[^*\n]+(?:\*[^*\n]+)*\*\*|(?<![*\w])\*[^*\s](?:[^*\n]*[^*\s])?\*(?![*\w])|\[[^\]\n]+\]\([^)\s]+\))/,
  );
  return parts.map((part, i) => {
    if (i % 2 === 0) return <Marked key={i} text={part} words={words} />;
    if (part[0] === "`")
      return (
        <code key={i} className="inline">
          <Marked text={part.slice(1, -1)} words={words} />
        </code>
      );
    if (part[0] === "*" && part[1] !== "*")
      return (
        <em key={i}>
          <Inline text={part.slice(1, -1)} words={words} />
        </em>
      );
    if (part[0] === "*")
      return (
        <strong key={i} className="font-semibold">
          <Inline text={part.slice(2, -2)} words={words} />
        </strong>
      );
    const cut = part.indexOf("](");
    return (
      <span key={i} title={part.slice(cut + 2, -1)} className="text-purple">
        <Inline text={part.slice(1, cut)} words={words} />
      </span>
    );
  });
}

const cells = (row: string) =>
  row
    .trim()
    .replace(/^\||\|$/g, "")
    .split(/(?<!\\)\|/)
    .map((cell) => cell.trim().replaceAll("\\|", "|"));
const rule = /^\s*\|?\s*:?-{2,}:?\s*(\|\s*:?-{2,}:?\s*)*\|?\s*$/;
const item = /^(\s*)([-*+]|\d+[.)])\s+(.*)$/;

/** What people and agents write, close to how a harness shows it. */
export function Markdown({ text, words }: { text: string } & Words) {
  const lines = text.split("\n");
  const blocks: ReactNode[] = [];
  let plain: string[] = [];
  const add = (block: ReactNode) => blocks.push(block);
  function flush() {
    const said = plain.join("\n").trim();
    plain = [];
    if (said)
      add(
        <p
          key={blocks.length}
          className="my-1.5 leading-relaxed wrap-anywhere whitespace-pre-wrap text-ink"
        >
          <Inline text={said} words={words} />
        </p>,
      );
  }
  for (let at = 0; at < lines.length; at++) {
    const line = lines[at];
    const fence = /^\s*(`{3,}|~{3,})/.exec(line)?.[1];
    const heading = /^#{1,6}\s+(.*)$/.exec(line);
    const listed = item.exec(line);
    if (fence) {
      flush();
      const from = at + 1;
      do at++;
      while (at < lines.length && !lines[at].trim().startsWith(fence));
      add(
        <pre
          key={blocks.length}
          className="my-2 overflow-x-auto rounded-md border border-line bg-surface p-2.5 text-xs leading-relaxed"
        >
          <Marked text={lines.slice(from, at).join("\n")} words={words} />
        </pre>,
      );
    } else if (heading) {
      flush();
      add(
        <h4 key={blocks.length} className="mt-4 mb-1.5 text-sm font-semibold">
          <Inline text={heading[1]} words={words} />
        </h4>,
      );
    } else if (line.includes("|") && rule.test(lines[at + 1] ?? "")) {
      flush();
      const head = cells(line);
      const rows: string[][] = [];
      for (at += 2; lines[at]?.includes("|"); at++) rows.push(cells(lines[at]));
      at--;
      const cell = "border-b border-line py-1.5 pr-4 text-left align-top";
      add(
        <div key={blocks.length} className="my-2 overflow-x-auto">
          <table className="border-collapse text-sm">
            <thead>
              <tr>
                {head.map((name, i) => (
                  <th key={i} className={cn(cell, "font-medium text-muted")}>
                    <Inline text={name} words={words} />
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {rows.map((row, i) => (
                <tr key={i}>
                  {row.map((value, j) => (
                    <td key={j} className={cell}>
                      <Inline text={value} words={words} />
                    </td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        </div>,
      );
    } else if (listed) {
      flush();
      const [, indent, sign, said] = listed;
      add(
        <div
          key={blocks.length}
          className="my-1 grid grid-cols-[auto_minmax(0,1fr)] gap-2 leading-relaxed wrap-anywhere"
          style={{ paddingLeft: Math.min(indent.length, 8) * 6 }}
        >
          <span className="text-muted">{/\d/.test(sign) ? sign : "•"}</span>
          <span>
            <Inline text={said} words={words} />
          </span>
        </div>,
      );
    } else if (/^\s*([-*_])(\s*\1){2,}\s*$/.test(line)) {
      flush();
      add(
        <hr
          key={blocks.length}
          className="my-3 border-0 border-t border-line"
        />,
      );
    } else if (!line.trim()) flush();
    else plain.push(line);
  }
  flush();
  return blocks;
}
