import amp from "./logos/amp.svg";
import antigravity from "./logos/antigravity.svg";
import claude from "./logos/claude.svg";
import cline from "./logos/cline.svg";
import copilot from "./logos/github-copilot.svg";
import cursor from "./logos/cursor.svg";
import geminiCli from "./logos/gemini-cli.svg";
import goose from "./logos/goose.svg";
import grok from "./logos/grok.svg";
import hermes from "./logos/hermes.svg";
import openclaw from "./logos/openclaw.svg";
import kiloCode from "./logos/kilo-code.svg";
import kiro from "./logos/kiro.svg";
import openai from "./logos/openai.svg";
import opencode from "./logos/opencode.svg";
import pi from "./logos/pi.svg";
import windsurf from "./logos/windsurf.svg";
import { cn } from "../ui";

// Single-colour marks follow the text colour so they stay legible in dark mode.
const logos: Record<string, { src: string; mono?: boolean }> = {
  Amp: { src: amp },
  Antigravity: { src: antigravity },
  "Claude Code": { src: claude },
  Cline: { src: cline, mono: true },
  Codex: { src: openai, mono: true },
  "Copilot CLI": { src: copilot, mono: true },
  Cursor: { src: cursor, mono: true },
  "Gemini CLI": { src: geminiCli },
  "GitHub Copilot": { src: copilot, mono: true },
  Goose: { src: goose, mono: true },
  Grok: { src: grok, mono: true },
  Hermes: { src: hermes, mono: true },
  OpenClaw: { src: openclaw },
  "Copilot · VS Code": { src: copilot, mono: true },
  "Kilo Code": { src: kiloCode, mono: true },
  Kiro: { src: kiro },
  OpenCode: { src: opencode, mono: true },
  Pi: { src: pi },
  Windsurf: { src: windsurf, mono: true },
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
  if (!logo)
    return (
      <span
        className={cn(
          base,
          "inline-grid place-items-center bg-bg text-[10px] leading-none font-[650] text-muted",
          className,
        )}
        aria-hidden="true"
      >
        {name.charAt(0)}
      </span>
    );
  if (logo.mono) {
    const url = `url("${logo.src}")`;
    return (
      <span
        className={cn(
          base,
          "bg-current [-webkit-mask:center/contain_no-repeat] [mask:center/contain_no-repeat]",
          className,
        )}
        aria-hidden="true"
        style={{ maskImage: url, WebkitMaskImage: url }}
      />
    );
  }
  return (
    <img
      className={cn(base, className)}
      src={logo.src}
      alt=""
      draggable={false}
    />
  );
}
