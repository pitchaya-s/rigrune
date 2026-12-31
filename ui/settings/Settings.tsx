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
                // The others say it all with their name and their controls.
                sources:
                  "For skills and .mcp.json files outside the usual harness folders.",
                roots:
                  "For a harness that keeps its files somewhere unusual. This moves no files.",
              }[panel as string]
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
                Some harnesses also read the folders of others. Switched on,
                they skip what you deployed only to another one.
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
              {known.length > 0 && (
                <p className="mt-4 mb-0">
                  Forgetting a machine also clears its offline list, comparisons
                  and pending checks here.
                </p>
              )}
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
