import { SelectField } from "../components/FilterMenu";
import { IconColorSettings } from "./IconColors";
import { SwitchButton } from "../components/SwitchButton";
import { useState, type ReactNode } from "react";
import { Check, Moon, Sun, SunMoon } from "lucide-react";
import { cn, line, seg, segButton } from "../components/ui";
import { ViewToggle } from "../components/ViewToggle";
import { allSources, sourceNames, type Source } from "../discover/sources";
import { motionLevels, type Motion } from "../lib/motion";
import { rescanKey, shortcut } from "../lib/shortcuts";
import { themes, type Theme } from "../lib/theme";
import {
  accents,
  fontSizes,
  sorts,
  uiSizes,
  usePreferences,
} from "./preferences";

function Row({
  title,
  description,
  children,
}: {
  title: string;
  description?: string;
  children: ReactNode;
}) {
  return (
    <div
      className={cn(
        line,
        "gap-4 border-b border-line py-3.5 short:py-3 last:border-0",
      )}
    >
      <div className="flex-1">
        <div className="font-medium">{title}</div>
        {description && <p className="mt-1 mb-0">{description}</p>}
      </div>
      {children}
    </div>
  );
}

function Switch({
  title,
  description,
  setting: [on, set],
}: {
  title: string;
  description?: string;
  setting: ReturnType<typeof usePreferences>["counts"];
}) {
  return (
    <Row title={title} description={description}>
      <SwitchButton title={title} on={on} set={set} />
    </Row>
  );
}

const schemes = {
  system: ["System", SunMoon],
  light: ["Light", Sun],
  dark: ["Dark", Moon],
} as const;
const colors = {
  Violet: "#6745cf",
  Blue: "#285ccc",
  Teal: "#1d6a5d",
  Rose: "#bc3465",
};

function Preview({ scheme }: { scheme: Theme }) {
  const [name, Icon] = schemes[scheme];
  const [theme, setTheme] = usePreferences().theme;
  return (
    <button
      aria-pressed={theme === scheme}
      onClick={() => setTheme(scheme)}
      className="flex-col gap-2 rounded-lg border border-line p-1.5 pb-2.5 aria-pressed:border-purple aria-pressed:bg-pale aria-pressed:text-purple aria-pressed:ring-1 aria-pressed:ring-purple"
    >
      <span
        aria-hidden
        className={cn(
          "relative flex h-24 short:h-20 w-full rounded-sm border border-line",
          scheme === "dark"
            ? "bg-[oklch(0.234_0.0076_var(--hue))]"
            : scheme === "light"
              ? "bg-white"
              : "bg-[linear-gradient(120deg,#fff_55%,oklch(0.234_0.0076_var(--hue))_55%)]",
        )}
      >
        <span
          className={cn(
            "flex w-[28%] flex-col gap-2 p-2.5 pt-4",
            scheme === "dark"
              ? "bg-[oklch(0.209_0.0064_var(--hue))] text-white"
              : "bg-[oklch(0.947_0.005_var(--hue))] text-[oklch(0.554_0.0118_var(--hue))]",
          )}
        >
          <span className="h-1 rounded-sm bg-current/40" />
          <span className="h-1 rounded-sm bg-accent" />
          <span className="h-1 rounded-sm bg-current/40" />
        </span>
        <span className="flex flex-1 flex-col gap-2.5 p-3.5 short:p-2.5 short:gap-2">
          <span className="h-2 w-1/2 rounded-sm bg-accent" />
          {[1, 2, 3].map((n) => (
            <span
              key={n}
              className="h-1.5 rounded-sm bg-[oklch(0.657_0.013_var(--hue)/0.4)]"
            />
          ))}
        </span>
      </span>
      <span className="flex items-center gap-1.5">
        <Icon className="size-4" />
        {name}
      </span>
    </button>
  );
}

const motionNotes: Record<Motion, string> = {
  system: "Follows your desktop: Full, or Off when it asks for less animation.",
  off: "Nothing moves. Loading spinners still turn.",
  subtle: "Quick fades on dialogs, menus and hover.",
  full: "Dialogs, menus, pages and panels move into place as they open.",
};

export function Appearance() {
  const {
    accent: [accent, setAccent],
    uiScale: [size, setSize],
    motion: [level, setLevel],
  } = usePreferences();
  return (
    <>
      <h3>Theme</h3>
      <div role="group" aria-label="Theme" className="grid grid-cols-3 gap-3">
        {themes.map((s) => (
          <Preview key={s} scheme={s} />
        ))}
      </div>
      <p>System follows your computer’s light or dark mode.</p>
      <Row
        title="UI size"
        description="Scale text, icons and controls throughout RigRune."
      >
        <SelectField
          label="UI size"
          className="w-38"
          options={uiSizes.map((n) => ({
            value: String(n),
            label: n === 100 ? "100% (default)" : n + "%",
          }))}
          value={String(size)}
          onChange={(value) =>
            setSize(uiSizes.find((n) => String(n) === value) ?? 100)
          }
        />
      </Row>
      <Row title="Accent color" description={accent}>
        <div role="group" aria-label="Accent color" className="flex gap-2.5">
          {accents.map((color) => (
            <button
              key={color}
              title={color}
              aria-label={color}
              aria-pressed={accent === color}
              className="size-7.5 rounded-full p-0 text-white ring-offset-2 ring-offset-surface aria-pressed:ring-2 aria-pressed:ring-purple"
              style={{ backgroundColor: colors[color] }}
              onClick={() => setAccent(color)}
            >
              {accent === color && <Check />}
            </button>
          ))}
        </div>
      </Row>
      <Row title="Motion" description={motionNotes[level]}>
        <div role="group" aria-label="Motion" className={seg}>
          {motionLevels.map((m) => (
            <button
              key={m}
              aria-pressed={level === m}
              className={segButton}
              onClick={() => setLevel(m)}
            >
              {m[0].toUpperCase() + m.slice(1)}
            </button>
          ))}
        </div>
      </Row>
    </>
  );
}

export function Interface() {
  const { counts, inspector, compact, confirmDelete } = usePreferences();
  return (
    <>
      <Switch
        title="Sidebar counts"
        description="Show resource totals beside views and collections."
        setting={counts}
      />
      <Switch
        title="Details panel"
        description="Show details for the selected resource. Selecting a row also opens this panel."
        setting={inspector}
      />
      <Switch
        title="Compact library"
        description="Reduce row spacing to fit more resources on screen."
        setting={compact}
      />
      <Switch
        title="Confirm resource deletion"
        description="Ask before deleting resources from this device or a connected machine."
        setting={confirmDelete}
      />
      <IconColorSettings />
      <h3>Keyboard shortcuts</h3>
      {Object.entries({
        Settings: shortcut(","),
        "Go to a page, collection or resource": shortcut("K"),
        "Search this page": shortcut("F"),
        Rescan: rescanKey,
      }).map(([title, key]) => (
        <div key={title} className={cn(line, "py-1.5 text-sm")}>
          <span>{title}</span>
          <kbd>{key}</kbd>
        </div>
      ))}
    </>
  );
}

export function EditorSettings() {
  const {
    wrap,
    fontSize: [size, setSize],
  } = usePreferences();
  return (
    <>
      <Row title="Font size" description="Applied to the source editor.">
        <div className={seg} role="group" aria-label="Font size">
          {fontSizes.map((n) => (
            <button
              className={segButton}
              key={n}
              aria-pressed={size === n}
              onClick={() => setSize(n)}
            >
              {n} px
            </button>
          ))}
        </div>
      </Row>
      <Switch
        title="Wrap long lines"
        description="Keep long lines in view without changing the file."
        setting={wrap}
      />
      <h3>Preview</h3>
      <code
        className={cn(
          "overflow-auto rounded-lg bg-bg p-4 leading-relaxed",
          wrap ? "whitespace-pre-wrap" : "whitespace-pre",
        )}
        style={{ fontSize: size }}
      >
        <span className="text-purple"># Code review</span>
        {
          "\n\nReview the changes and summarize any issues with the project configuration."
        }
      </code>
    </>
  );
}

export function PrivacySettings() {
  const { hideSecrets, searchSessions, showPrivate } = usePreferences();
  return (
    <>
      <Switch
        title="Hide secrets"
        description="Take out passwords, keys and tokens when RigRune shows what an MCP server wrote, or when you share a collection. The text reads [hidden] there."
        setting={hideSecrets}
      />
      <Switch
        title="Search sessions"
        description="Keep a copy of the messages in your sessions on this computer, without secrets, so that Sessions can search them. Turning this off deletes the copy. The harnesses' own logs stay."
        setting={searchSessions}
      />
      <Switch
        title="Show private files"
        description="Open files with sign-in and account details, such as ~/.claude.json, read-only. Avoid sharing your screen while one is open."
        setting={showPrivate}
      />
    </>
  );
}

const sourceNotes: Record<Source, string> = {
  skills: "Third-party directory of skills hosted on GitHub.",
  skillsmp:
    "Third-party index of skill folders on GitHub. Shares a small daily quota.",
  agentskills: "Third-party directory of agent skills.",
  copilot: "Skills that GitHub collects for Copilot. They work in any harness.",
  plugins:
    "The plugins in Anthropic's two marketplaces. Pick the skills, agents, commands, hooks and MCP servers you want.",
  aitmpl:
    "Third-party catalog of Claude Code agents, commands and hooks from one GitHub repository.",
  claudeskills: "Third-party index of agents and commands across GitHub.",
  mcp: "The official Model Context Protocol registry of servers.",
  github: "GitHub's own registry of MCP servers. Also searches descriptions.",
  docker: "MCP servers that run in Docker containers, and remote ones.",
};

export function WorkspaceSettings() {
  const [draft, setDraft] = useState<string>();
  const {
    deployView,
    discoverView,
    sort: [sort, setSort],
    hideOwned,
    relatedCount: [count, setCount],
    searchSources,
    grouping: [group, setGroup],
    accountSwitching,
  } = usePreferences();
  return (
    <>
      <h3>Discover</h3>
      <Row title="Marketplace layout">
        <ViewToggle
          label="Marketplace layout"
          view={discoverView[0]}
          onChange={discoverView[1]}
        />
      </Row>
      <Row title="Sort results">
        <SelectField
          label="Sort results"
          className="w-44"
          value={sort}
          onChange={setSort}
          options={sorts}
        />
      </Row>
      <Row
        title="Related skills per section"
        description="Sets the preview size for “From the same repo” and “Similar skills”."
      >
        <input
          className="w-24"
          aria-label="Related skills per section"
          type="number"
          min={1}
          step={1}
          value={draft ?? count}
          onChange={({ currentTarget }) => {
            setDraft(currentTarget.value);
            const n = currentTarget.valueAsNumber;
            if (Number.isSafeInteger(n) && n > 0) setCount(n);
          }}
          onBlur={() => setDraft(undefined)}
        />
      </Row>
      <Switch
        title="Hide items in library"
        description="Hide results that match a resource name in your library."
        setting={hideOwned}
      />
      <h3>Discover search sources</h3>
      {allSources.map((source) => (
        <Switch
          key={source}
          title={sourceNames[source]}
          description={sourceNotes[source]}
          setting={searchSources[source]}
        />
      ))}
      <h3>Deploy &amp; sync</h3>
      <Row
        title="Deployment layout"
        description="Add collections to one place in the list, or compare places in the grid."
      >
        <ViewToggle
          label="Deployment layout"
          view={deployView[0]}
          onChange={deployView[1]}
        />
      </Row>
      <Row title="Group grid rows" description="For multiple destinations.">
        <div className={seg} role="group" aria-label="Group grid rows">
          {(["collection", "location"] as const).map((g) => (
            <button
              className={segButton}
              key={g}
              aria-pressed={group === g}
              onClick={() => setGroup(g)}
            >
              By {g}
            </button>
          ))}
        </div>
      </Row>
      <h3>Usage &amp; accounts</h3>
      <Switch
        title="Saved account switching"
        description="Keep extra Codex, Claude Code and Antigravity sign-ins and choose which one new sessions use. Saved sign-ins go to your keyring when it is unlocked, or a private file on machines without one."
        setting={accountSwitching}
      />
    </>
  );
}
