# Settings and shortcuts

Press **Ctrl+,** to open Settings. Check the destination shown in the panel before changing machine-specific paths.

| Panel | What you can change |
| --- | --- |
| Appearance | Theme, UI size, accent and motion |
| Interface | Sidebar totals, library density, details panel, deletion confirmation and resource icons |
| Harnesses | Which harnesses appear and their order |
| Editor | Source font size and line wrapping |
| Privacy | [**Hide secrets**](privacy.md#secrets) in server output and shared collections, [**Search sessions**](sessions.md#what-rigrune-keeps), [**Update suggestions**](projects.md#where-the-percentages-come-from), and **Show private files** for read-only access to files like `~/.claude.json` |
| Workspace | Discover directories, related skills, result sorting and saved account switching |
| Machines | Machines added by address or pairing code |
| About | The installed version and a check for newer ones |
| Deployment | Links or copies for future deployments, whether [Git shows them](deploy.md#keep-deployments-out-of-git), and [deployment isolation](deploy.md#deployment-isolation) for each harness |
| Projects | Project folders on the selected machine, with suggestions from Claude Code and Codex |
| Resource folders | Extra scan locations |
| Home directories | Where a harness keeps its files, if you [moved its folder](troubleshooting.md#my-harness-keeps-its-files-somewhere-else) |
| Agents | A skill that [teaches your agents to use RigRune](run.md#let-agents-use-rigrune) |

## Restore deletion prompts

Open **Interface** and turn on **Confirm resource deletion** to see the dialog again after choosing **Never show again**. The preference applies to every machine you manage from this device. You can still [undo a deletion](library.md#delete-resources) with prompts turned off.

![Interface settings with Confirm resource deletion enabled](assets/interface-light.png#only-light){ .preview loading=lazy }
![Interface settings with Confirm resource deletion enabled](assets/interface-dark.png#only-dark){ .preview loading=lazy }

## Make the interface easier to read

Choose **Appearance → UI size**. The options are 80%, 90%, 100% (default), 110%, 125% and 150%. Text, controls and icons resize immediately. On narrow layouts, selecting a resource opens details over the list. Close the panel to return to the full list.

UI size stays in the local GUI. To enlarge only source text, use **Editor → Font size** instead. **Restore defaults** resets all settings in the current panel.

![Appearance panel showing System, Light and Dark themes, UI size at 100 percent, accent colors and motion levels](assets/settings-light.png#only-light){ .preview loading=lazy }
![Appearance panel showing System, Light and Dark themes, UI size at 100 percent, accent colors and motion levels](assets/settings-dark.png#only-dark){ .preview loading=lazy }

Choose **System** to follow your desktop’s color scheme. **Light** and **Dark** stay fixed when the desktop theme changes. The theme button in this documentation changes the examples independently.

**Motion** sets how much the interface moves:

| Level | What moves |
| --- | --- |
| Off | Nothing. Loading spinners still turn, so you can tell RigRune is working. |
| Subtle | Dialogs and menus fade in, and buttons fade their color on hover. |
| Full | Dialogs rise, menus grow from their button, pages and the details panel slide into place, opened sections unfold, new messages rise in and usage meters fill. |
| System | Full, or Off when your desktop asks for less animation. This is the default. |

## Choose harnesses

The desktop and CLI use the same default order. Drag rows in **Settings → Harnesses** or use the arrows to choose your own order. **Restore defaults** resets the order and shows all harnesses.

Disabling a harness hides it from the relevant views without uninstalling it or removing existing deployments. Use **Deploy** to remove a deployment.

```bash
rigrune harnesses
rigrune harness enable codex
rigrune harness order codex claude opencode
rigrune harness models codex       # the models it offers
```

RigRune's tests cover the file locations and formats of all ten harnesses. A harness can still change them in an update. [Report it](https://github.com/pitchaya-s/rigrune/issues/new?template=harness.yml) if one stops working.

Change the settings in these panels from a terminal too. `rigrune settings` lists them with what each one takes:

```bash
rigrune settings
rigrune settings set theme dark
rigrune settings reset theme
```

Shared preferences usually live in `~/.local/share/rigrune/preferences.json`. Open the updated GUI once to import existing choices. Reload the GUI after changing a shared setting from the CLI.

## Keyboard shortcuts

| Shortcut | Action |
| --- | --- |
| **Ctrl+,** | Open Settings |
| **Ctrl+K** | Go to a page, collection, resource or machine |
| **Ctrl+F** | Search the current page |
| **F5** | Rescan |
| **Esc** | Leave Settings or dismiss an open menu |
