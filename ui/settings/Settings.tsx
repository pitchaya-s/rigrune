import { useState } from "react";
import {
  ArrowUpRight,
  ArrowLeft,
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
} from "lucide-react";
import { usePreferences } from "./preferences";
import { RuneMark } from "../components/RuneMark";
import { alert, cn, pageScope, outline } from "../components/ui";
import {
  ConnectForm,
  MachineList,
  type MachineActions,
} from "../app/MachinePicker";
import {
  Appearance,
  Interface,
  EditorSettings,
  WorkspaceSettings,
} from "./DevicePanels";
import { type CatalogSettings, Paths } from "./Paths";
import { HarnessSettings } from "./HarnessSettings";
import { RootMappings } from "./RootMappings";

const panels = {
  appearance: ["Appearance", Palette],
  interface: ["Interface", PanelsTopLeft],
  harnesses: ["Harnesses", Columns3],
  editor: ["Editor", CodeXml],
  workspace: ["Workspace", LayoutDashboard],
  machines: ["Machines", Monitor],
  projects: ["Projects", FolderGit2],
  sources: ["Resource folders", FolderOpen],
  roots: ["Home directories", House],
} as const;
type Panel = keyof typeof panels;
type Props = CatalogSettings &
  MachineActions & {
    start: Panel;
    close: () => void;
    manage: () => void;
    clearError: () => void;
  };

export function Settings({
  start,
  close,
  manage,
  clearError,
  problem,
  connect,
  machine,
  known,
  remember,
  busy,
  snapshot,
  save,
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
    panel === "workspace";
  function link(id: Panel) {
    const [label, Icon] = panels[id];
    return (
      <button
        key={id}
        disabled={busy}
        aria-current={panel === id ? "page" : undefined}
        className="my-0.5 w-full justify-start gap-3 px-3 py-2.75 text-base hover:text-ink aria-[current]:bg-(--rail-selected) aria-[current]:text-ink aria-[current]:[&_svg]:text-(--rail-accent)"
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
      className="grid h-screen grid-cols-[242px_minmax(0,1fr)] overflow-hidden max-[1150px]:grid-cols-[220px_minmax(0,1fr)]"
    >
      <aside className="sidebar flex flex-col overflow-auto px-4 pb-4">
        <div className="flex h-18 shrink-0 items-center border-b border-line">
          <button
            autoFocus
            onClick={close}
            disabled={busy}
            className="w-full justify-start px-3 hover:text-ink focus-visible:-outline-offset-2"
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
        <div className="mt-7 flex items-center gap-2.5 px-3 text-[21px] font-[680] tracking-[-0.6px] text-ink short:mt-4">
          <RuneMark className="size-6.5 text-(--rail-accent)" /> Settings
        </div>
        <nav aria-label="Settings panels">
          <h3 className="mx-3">Preferences</h3>
          {link("appearance")}
          {link("interface")}
          {link("harnesses")}
          {link("editor")}
          {link("workspace")}
          {link("machines")}
          <h3 className="mx-3 flex items-center gap-1.5" title={host}>
            {machine.alias ? (
              <Server className="size-3.5" />
            ) : (
              <Monitor className="size-3.5" />
            )}
            <span className="truncate">{host}</span>
          </h3>
          {link("projects")}
          {link("sources")}
          {link("roots")}
        </nav>
      </aside>
      <main
        key={panel}
        aria-label={panels[panel][0]}
        className={cn(
          pageScope,
          "overflow-auto px-12 py-12 short:py-7 max-[1100px]:px-8 [scrollbar-gutter:stable]",
        )}
      >
        <div className="mx-auto max-w-[780px]">
          <header className="mb-6 border-b border-line pb-5">
            <div className="flex items-center justify-between">
              <h1 className="text-[26px]">{panels[panel][0]}</h1>
              {localPanel && (
                <button
                  className="text-muted hover:text-ink [&_svg]:size-3.75"
                  onClick={() => resetPanel(panel)}
                  title={"Restore defaults for " + panels[panel][0]}
                >
                  <RotateCcw /> Reset panel
                </button>
              )}
            </div>
            <p className="mb-0 mt-1.5 text-base">
              {
                {
                  appearance:
                    "Choose a theme and accent color for RigRune on this device.",
                  harnesses:
                    "Choose which harnesses appear in Readers and Deploy on this device. Drag rows or use the arrows to change their order.",
                  interface: "Customize the sidebar and library layout.",
                  workspace:
                    "Set the views and filters for Discover and Deploy & sync.",
                  editor:
                    "Choose how source files appear in the built-in editor.",
                  machines:
                    "Manage the computers you connect to from this device.",
                  projects: "Project scopes on " + destination,
                  sources: "Additional scan locations on " + destination,
                  roots: "Harness locations on " + destination,
                }[panel]
              }
            </p>
          </header>

          {problem && (
            <p role="alert" className={alert}>
              {problem}
            </p>
          )}
          {panel === "appearance" && <Appearance />}
          {panel === "harnesses" && (
            <HarnessSettings harnesses={snapshot.harnesses} />
          )}
          {panel === "interface" && <Interface />}
          {panel === "workspace" && <WorkspaceSettings />}
          {panel === "editor" && <EditorSettings />}
          {panel === "machines" && (
            <>
              <p>
                Select a machine to open its library. Forgetting a machine also
                clears its local offline list, comparisons and pending checks.
              </p>
              <MachineList
                machine={machine}
                known={known}
                remember={remember}
                busy={busy}
                choose={connect}
              />
              <h3>Add and switch</h3>
              <ConnectForm known={known} busy={busy} choose={connect} />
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
          {panel === "roots" && <RootMappings {...catalog} />}
        </div>
      </main>
    </div>
  );
}
