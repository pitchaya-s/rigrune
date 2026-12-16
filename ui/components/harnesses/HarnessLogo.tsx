import codex from "@lobehub/icons-static-svg/icons/codex-color.svg";
import anthropic from "@lobehub/icons-static-svg/icons/anthropic.svg";
import google from "@lobehub/icons-static-svg/icons/google-color.svg";
import amp from "@lobehub/icons-static-svg/icons/amp-color.svg";
import antigravity from "@lobehub/icons-static-svg/icons/antigravity-color.svg";
import claude from "@lobehub/icons-static-svg/icons/claude-color.svg";
import cline from "@lobehub/icons-static-svg/icons/cline.svg";
import copilot from "@lobehub/icons-static-svg/icons/githubcopilot.svg";
import cursor from "@lobehub/icons-static-svg/icons/cursor.svg";
import geminiCli from "@lobehub/icons-static-svg/icons/geminicli-color.svg";
import goose from "@lobehub/icons-static-svg/icons/goose.svg";
import grok from "@lobehub/icons-static-svg/icons/grok.svg";
import hermes from "@lobehub/icons-static-svg/icons/hermesagent.svg";
import openclaw from "@lobehub/icons-static-svg/icons/openclaw-color.svg";
import kiloCode from "@lobehub/icons-static-svg/icons/kilocode.svg";
import kiro from "@lobehub/icons-static-svg/icons/kiro-color.svg";
import openrouter from "@lobehub/icons-static-svg/icons/openrouter.svg";
import openai from "@lobehub/icons-static-svg/icons/openai.svg";
import opencode from "@lobehub/icons-static-svg/icons/opencode.svg";
import pi from "@lobehub/icons-static-svg/icons/pi.svg";
import windsurf from "@lobehub/icons-static-svg/icons/windsurf.svg";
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
  Amp: { src: amp },
  Antigravity: { src: antigravity },
  "Claude Code": { src: claude },
  Cline: { src: cline, mono: true, background: "bg-[#323B43] text-white" },
  Codex: { src: codex },
  "Copilot CLI": { src: copilot, mono: true },
  Cursor: { src: cursor, mono: true },
  "Gemini CLI": { src: geminiCli },
  "GitHub Copilot": { src: copilot, mono: true },
  Goose: { src: goose, mono: true },
  Grok: { src: grok, mono: true },
  Hermes: { src: hermes, mono: true, background: "bg-white text-black" },
  OpenClaw: { src: openclaw },
  "Copilot · VS Code": { src: copilot, mono: true },
  "Kilo Code": { src: kiloCode, background: "bg-[#F8F676]" },
  Kiro: { src: kiro },
  OpenCode: { src: opencode, mono: true },
  Pi: { src: pi, mono: true },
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
