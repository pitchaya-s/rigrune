import { useState } from "react";
import {
  ArrowUpRight,
  ArrowLeft,
  Bot,
  RotateCcw,
  CodeXml,
  Columns3,
  FolderGit2,
  FolderOpen,
  House,
  LayoutDashboard,
  Monitor,
  Palette,
  PanelsTopLeft,
  Server,
  ShieldCheck,
  Files,
  Info,
  Plus,
} from "lucide-react";
import { usePreferences } from "./preferences";
import { RuneMark } from "../components/RuneMark";
import {
  alert,
  cn,
  workspaceColumns,
  workspacePage,
  sidebar,
  sidebarItem,
  primary,
  outline,
  pageBar,
} from "../components/ui";
import { MachineList, type MachineActions } from "../app/MachinePicker";
import {
  Appearance,
  Interface,
  EditorSettings,
  PrivacySettings,
  WorkspaceSettings,
} from "./DevicePanels";
import { type CatalogSettings, Paths } from "./Paths";
import { HarnessSettings } from "./HarnessSettings";
import { DeploymentSettings } from "./DeploymentSettings";
import { DeploymentIsolation } from "./DeploymentIsolation";
import { Agents } from "./Agents";
import type { Row } from "../deploy/stations";
import type { Snapshot } from "../lib/types";
import { About } from "./About";
import { RootMappings } from "./RootMappings";

const panels = {
  appearance: ["Appearance", Palette],
  interface: ["Interface", PanelsTopLeft],
  harnesses: ["Harnesses", Columns3],
  editor: ["Editor", CodeXml],
  privacy: ["Privacy", ShieldCheck],
  workspace: ["Workspace", LayoutDashboard],
  machines: ["Machines", Monitor],
  projects: ["Projects", FolderGit2],
  sources: ["Resource folders", FolderOpen],
  roots: ["Home directories", House],
  deployment: ["Deployment", Files],
  agents: ["Agents", Bot],
  about: ["About", Info],
} as const;
type Panel = keyof typeof panels;
type Props = CatalogSettings &
  MachineActions & {
    start: Panel;
    close: () => void;
    setBusy: (v: boolean) => void;
    changed: (snapshot: Snapshot) => void;
    manage: () => void;
    clearError: () => void;
    deploy: (rows: Row[]) => void;
  };

export function Settings({
  start,
  close,
  manage,
  clearError,
  deploy,
  addMachine,
  problem,
  connect,
  machine,
  known,
  remember,
  busy,
  snapshot,
  save,
  setBusy,
  changed,
}: Props) {
  const [panel, select] = useState(start);
  const catalog = { snapshot, save, busy };
  const host = machine.alias || "This computer";
  const destination = machine.alias || "this computer";
  const { resetPanel } = usePreferences();
  const localPanel =
    panel === "appearance" ||
    panel === "interface" ||
    panel === "harnesses" ||
    panel === "editor" ||
    panel === "privacy" ||
    panel === "workspace";
  function link(id: Panel) {
    const [label, Icon] = panels[id];
    return (
      <button
        key={id}
        disabled={busy}
        aria-current={panel === id ? "page" : undefined}
        className={cn(
          sidebarItem,
          "hover:text-ink aria-[current]:bg-(--rail-selected) aria-[current]:text-ink aria-[current]:[&_svg]:text-(--rail-accent)",
        )}
        onClick={() => {
          clearError();
          select(id);
        }}
      >
        <Icon />
        {label}
      </button>
    );
  }
  return (
    <div
      data-page="settings"
      className={cn(workspaceColumns, "grid h-full overflow-hidden")}
    >
      <aside className={cn(sidebar, "overflow-auto")}>
        <div className="grid h-15 shrink-0 grid-cols-[37px_minmax(0,1fr)] items-center text-md font-semibold text-ink">
          <RuneMark className="size-6 justify-self-center text-(--rail-accent)" />{" "}
          Settings
        </div>
        <div className="border-b border-line pb-2.5 short:pb-1.5">
          <button
            autoFocus
            onClick={close}
            disabled={busy}
            className={cn(
              sidebarItem,
              "text-base font-medium hover:text-ink focus-visible:-outline-offset-2",
            )}
          >
            <ArrowLeft /> Back{" "}
            <kbd
              aria-hidden
              className="ml-auto border-(--rail-machine-border) bg-transparent text-muted"
            >
              Esc
            </kbd>
          </button>
        </div>
        <nav aria-label="Settings panels">
          <h3 className="mx-2.5 mt-4 mb-1.5">Preferences</h3>
          {link("appearance")}
          {link("interface")}
          {link("harnesses")}
          {link("editor")}
          {link("privacy")}
          {link("workspace")}
          {link("machines")}
          {link("about")}
          <h3
            className="mx-2.5 mt-4 mb-1.5 flex items-center gap-1.5"
            title={host}
          >
            {machine.alias ? (
              <Server className="size-3.5" />
            ) : (
              <Monitor className="size-3.5" />
            )}
            <span className="truncate">{host}</span>
          </h3>
          {link("deployment")}
          {link("projects")}
          {link("sources")}
          {link("roots")}
          {link("agents")}
        </nav>
      </aside>
      <main
        key={panel}
        aria-label={panels[panel][0]}
        className={cn(workspacePage, "motion-full:animate-page-in")}
      >
        <div className="mx-auto max-w-[1580px]">
          <header className={cn(pageBar, "justify-between")}>
            <h1 className="text-base tracking-normal">{panels[panel][0]}</h1>
            {panel === "machines" && (
              <button
                className={primary}
                disabled={busy}
                aria-haspopup="dialog"
                onClick={addMachine}
              >
                <Plus />
                Add machine
              </button>
            )}
            {localPanel && (
              <button
                className="text-muted hover:text-ink [&_svg]:size-3.75"
                onClick={() => resetPanel(panel)}
                title={"Restore defaults for " + panels[panel][0]}
              >
                <RotateCcw /> Restore defaults
              </button>
            )}
          </header>
          <div className="max-w-[840px]">
            <p className="mt-0 mb-4 empty:hidden">
              {
                {
                  appearance:
                    "Choose the theme, UI size and accent color for this device.",
                  harnesses:
                    "Choose which harnesses RigRune shows on this device, and in what order. Hiding one keeps its files and deployments.",
                  interface: "Customize the sidebar and library layout.",
                  workspace:
                    "Choose online search sources and customize views for Discover and Deploy & sync.",
                  editor:
                    "Choose how source files appear in the built-in editor.",
                  privacy:
                    "Choose what RigRune shows of passwords, keys and account files on this device.",
                  machines: "Select a machine to open its library.",
                  deployment:
                    "Choose how RigRune installs skills and other files at new destinations on " +
                    destination +
                    ".",
                  agents:
                    "Let your agents manage this setup, and hand work to each other.",
                  projects:
                    "RigRune reads each project's own configuration and can deploy to it.",
                  sources:
                    "RigRune reads the usual harness folders on its own. Add any other folder that holds skills or a .mcp.json file.",
                  roots:
                    "Set this if a harness keeps its files somewhere unusual on " +
                    destination +
                    ". It changes where RigRune looks and deploys, and moves nothing.",
                  about: "",
                }[panel]
              }
            </p>

            {problem && (
              <p role="alert" className={alert}>
                {problem}
              </p>
            )}
            {panel === "deployment" && (
              <>
                <DeploymentSettings {...catalog} />
                <h3>Deployment isolation</h3>
                <p className="mt-0 mb-3">
                  Some harnesses also read other harnesses' folders. With a
                  switch on, they skip what you deployed only to another one, as
                  far as their own settings allow.
                </p>
                <DeploymentIsolation
                  machine={machine}
                  snapshot={snapshot}
                  busy={busy}
                  setBusy={setBusy}
                  changed={changed}
                />
              </>
            )}
            {panel === "agents" && (
              <Agents
                machine={machine}
                snapshot={snapshot}
                busy={busy}
                setBusy={setBusy}
                changed={changed}
                deploy={deploy}
              />
            )}
            {panel === "appearance" && <Appearance />}
            {panel === "harnesses" && (
              <HarnessSettings harnesses={snapshot.harnesses} />
            )}
            {panel === "interface" && <Interface />}
            {panel === "workspace" && <WorkspaceSettings />}
            {panel === "editor" && <EditorSettings />}
            {panel === "privacy" && <PrivacySettings />}
            {panel === "machines" && (
              <>
                <MachineList
                  machine={machine}
                  known={known}
                  remember={remember}
                  busy={busy}
                  choose={connect}
                />
                <p className="mt-4 mb-0">
                  Forgetting a machine clears its offline list, comparisons and
                  pending checks on this device.
                </p>
                <button
                  className={cn(outline, "mt-4")}
                  disabled={busy}
                  onClick={manage}
                >
                  Offline lists &amp; outcomes <ArrowUpRight />
                </button>
              </>
            )}
            {(panel === "projects" || panel === "sources") && (
              <Paths kind={panel} {...catalog} />
            )}
            {panel === "about" && <About />}
            {panel === "roots" && <RootMappings {...catalog} />}
          </div>
        </div>
      </main>
    </div>
  );
}
