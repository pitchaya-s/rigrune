# Settings and shortcuts

Press **Ctrl+,** to open Settings. Check the destination shown in the panel before changing machine-specific paths.

| Panel | What you can change |
| --- | --- |
| Appearance | Theme, accent, reduced motion and UI size |
| Interface | Sidebar totals, library density, details panel and resource icons |
| Harnesses | Which harnesses appear and their order |
| Editor | Source font size and line wrapping |
| Workspace | Discover directories, related skills, result sorting, deployment layout and saved account switching |
| Machines | Registered SSH aliases |
| Deployment | Links or copies for future deployments |
| Projects | Project roots on the selected machine |
| Resource folders | Extra scan locations |

## Make the interface easier to read

Choose **Appearance → UI size**. The options are 80%, 90%, 100% (default), 110%, 125% and 150%. Text, controls and icons resize immediately. On narrow layouts, selecting a resource opens details over the list. Close the panel to return to the full list.

UI size stays in the local GUI. To enlarge only source text, use **Editor → Font size** instead. **Reset panel** restores all settings in the current panel.

![Appearance panel showing System, Light and Dark themes and UI size at 100 percent](assets/settings-light.png#only-light){ .preview loading=lazy }
![Appearance panel showing System, Light and Dark themes and UI size at 100 percent](assets/settings-dark.png#only-dark){ .preview loading=lazy }

Choose **System** to follow your desktop’s color scheme. **Light** and **Dark** stay fixed when the desktop theme changes. The theme button in this documentation changes the examples independently.

## Choose harnesses

Disabling a harness hides it from the relevant views without uninstalling it or removing existing deployments. Use **Deploy & sync** to disable an assignment.

```bash
rigrune harnesses
rigrune harness enable codex
rigrune harness order codex claude opencode
```

Claude Code, Codex, Cursor, Gemini CLI and OpenCode are **supported**: RigRune's tests cover their file locations and formats, and breakages in them are fixed first. The other harnesses are marked **Experimental** in Settings and in `rigrune harnesses`. They work from published formats but can break when the harness changes. [Report it](https://github.com/pitchaya-s/rigrune/issues/new?template=harness.yml) if one does.

Shared preferences usually live in `~/.local/share/rigrune/preferences.json`. Open the updated GUI once to import existing choices. Reload the GUI after changing a shared setting from the CLI.

## Keyboard shortcuts

| Shortcut | Action |
| --- | --- |
| **Ctrl+,** | Open Settings |
| **Ctrl+K** | Search the library |
| **F5** | Rescan |
| **Esc** | Leave Settings or dismiss an open menu |
