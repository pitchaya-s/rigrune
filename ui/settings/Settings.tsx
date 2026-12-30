import { useState } from "react";
import {
  ArrowUpRight,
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
  ShieldCheck,
  Files,
  Info,
  Plus,
} from "lucide-react";
import { usePreferences } from "./preferences";
import { Pane, PaneHeading, PaneItem } from "../components/Pane";
import { PageHeader } from "../components/WorkspacePanels";
import { alert, cn, workspacePage, primary, outline } from "../components/ui";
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
    /** Not only saving a change that already shows. */
    working: boolean;
    setBusy: (v: boolean) => void;
    changed: (snapshot: Snapshot) => void;
    manage: () => void;
    clearError: () => void;
    deploy: (rows: Row[]) => void;
  };

export function Settings({
  start,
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
  working,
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
      <PaneItem
        key={id}
        icon={<Icon />}
        label={label}
        disabled={working}
        current={panel === id}
        onClick={() => {
          clearError();
          select(id);
        }}
      />
    );
  }
  return (
    <>
      <Pane title="Settings" label="Settings panels">
        {link("appearance")}
        {link("interface")}
        {link("harnesses")}
        {link("editor")}
        {link("privacy")}
        {link("workspace")}
        {link("machines")}
        {link("about")}
        <PaneHeading>{host}</PaneHeading>
        {link("deployment")}
        {link("projects")}
        {link("sources")}
        {link("roots")}
        {link("agents")}
      </Pane>
      <main
        key={panel}
        data-page="settings"
        aria-label={panels[panel][0]}
        className={cn(
          workspacePage,
          "col-[2/-1] row-[1/-1] motion-full:animate-page-in",
        )}
      >
        <PageHeader title={panels[panel][0]} scrolls>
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
        </PageHeader>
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
                  "Choose online search sources and customize views for Discover and Deploy.",
                editor:
                  "Choose how source files appear in the built-in editor.",
                privacy:
                  "Choose what RigRune shows and keeps of your private data on this device.",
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
                Some harnesses also read other harnesses' folders. With a switch
                on, they skip what you deployed only to another one, as far as
                their own settings allow.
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
      </main>
    </>
  );
}
