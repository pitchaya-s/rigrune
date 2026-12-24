import codex from "@lobehub/icons-static-svg/icons/codex-color.svg";
import anthropic from "@lobehub/icons-static-svg/icons/anthropic.svg";
import google from "@lobehub/icons-static-svg/icons/google-color.svg";
import antigravity from "@lobehub/icons-static-svg/icons/antigravity-color.svg";
import claude from "@lobehub/icons-static-svg/icons/claude-color.svg";
import copilot from "@lobehub/icons-static-svg/icons/githubcopilot.svg";
import cursor from "@lobehub/icons-static-svg/icons/cursor.svg";
import geminiCli from "@lobehub/icons-static-svg/icons/geminicli-color.svg";
import grok from "@lobehub/icons-static-svg/icons/grok.svg";
import kiloCode from "@lobehub/icons-static-svg/icons/kilocode.svg";
import kiro from "@lobehub/icons-static-svg/icons/kiro-color.svg";
import openrouter from "@lobehub/icons-static-svg/icons/openrouter.svg";
import openai from "@lobehub/icons-static-svg/icons/openai.svg";
import opencode from "@lobehub/icons-static-svg/icons/opencode.svg";
import { Folder, Library } from "lucide-react";
import { cn } from "../ui";

// Single-colour marks follow the text colour so they stay legible in dark mode.
const logos: Record<
  string,
  { src: string; mono?: boolean; background?: string }
> = {
  Anthropic: { src: anthropic, mono: true },
  Google: { src: google },
  OpenRouter: { src: openrouter, mono: true },
  OpenAI: { src: openai, mono: true },
  Antigravity: { src: antigravity },
  "Claude Code": { src: claude },
  Codex: { src: codex },
  "Copilot CLI": { src: copilot, mono: true },
  Cursor: { src: cursor, mono: true },
  "Gemini CLI": { src: geminiCli },
  "GitHub Copilot": { src: copilot, mono: true },
  Grok: { src: grok, mono: true },
  "Copilot · VS Code": { src: copilot, mono: true },
  "Kilo Code": { src: kiloCode, background: "bg-[#F8F676]" },
  Kiro: { src: kiro },
  OpenCode: { src: opencode, mono: true },
};

const base = "inline-block size-4 flex-none rounded-[3px] align-[-3px]";

export function HarnessLogo({
  name,
  className,
}: {
  name: string;
  className?: string;
}) {
  const logo = logos[name];
  // These aren't harnesses, so they get a plain icon.
  const Place = { "Local folder": Folder, Library }[name];
  if (Place)
    return (
      <Place
        className={cn(base, "rounded-none text-muted", className)}
        aria-hidden="true"
      />
    );
  if (!logo)
    return (
      <span
        className={cn(
          base,
          "inline-grid place-items-center bg-bg text-2xs leading-none font-semibold text-muted",
          className,
        )}
        aria-hidden="true"
      >
        {name.charAt(0)}
      </span>
    );
  if (logo.mono) {
    const url = `url("${logo.src}")`;
    const mask = { maskImage: url, WebkitMaskImage: url };
    const shape =
      "[-webkit-mask:center/contain_no-repeat] [mask:center/contain_no-repeat]";
    if (logo.background)
      return (
        <span
          className={cn(base, logo.background, "p-[2px]", className)}
          aria-hidden="true"
        >
          <span
            className={cn("block size-full bg-current", shape)}
            style={mask}
          />
        </span>
      );
    return (
      <span
        className={cn(base, "bg-current", shape, className)}
        aria-hidden="true"
        style={mask}
      />
    );
  }
  return (
    <img
      className={cn(base, logo.background, className)}
      src={logo.src}
      alt=""
      draggable={false}
    />
  );
}

// Several harnesses as a row of logos, for compact captions. Past `max`,
// the rest collapse into +N. The names stay available as text.
export function HarnessLogos({
  names,
  max = 4,
}: {
  names: string[];
  max?: number;
}) {
  const shown = names.length > max ? names.slice(0, max - 1) : names;
  return (
    <span className="flex items-center gap-1.5" title={names.join(", ")}>
      {shown.map((name) => (
        <HarnessLogo key={name} name={name} />
      ))}
      {names.length > shown.length && (
        <small className="text-xs text-muted tabular-nums" aria-hidden="true">
          +{names.length - shown.length}
        </small>
      )}
      <span className="sr-only">{names.join(", ")}</span>
    </span>
  );
}

// Logos are 16px wide with 6px between them. Allow another 6px before +N.
export const logosWidth = (n: number) => n * 22 - 6;
export const countWidth = (n: number) => 8 + String(n).length * 8;

/** As many logos as a table column fits, then how many are left. */
export function FittedLogos({
  names,
  width,
}: {
  names: string[];
  width: number;
}) {
  let shown = names.length;
  if (logosWidth(shown) > width) {
    shown = Math.floor(width / 22);
    while (shown && shown * 22 + countWidth(names.length - shown) > width)
      shown--;
  }
  return (
    <span
      className="flex items-center gap-2 overflow-hidden text-xs whitespace-nowrap text-muted"
      title={names.join(", ")}
    >
      <span className="inline-flex flex-none gap-1.5">
        {names.slice(0, shown).map((name) => (
          <HarnessLogo key={name} name={name} />
        ))}
      </span>
      {names.length > shown && (
        <small
          className="-ml-0.5 flex-none [font-size:inherit]"
          aria-hidden="true"
        >
          +{names.length - shown}
        </small>
      )}
      <span className="sr-only">{names.join(", ")}</span>
    </span>
  );
}
