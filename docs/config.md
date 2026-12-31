# One config for every harness

Effort, approvals, telemetry, theme: every harness has these settings, each with names and values of its own. Choose them once in RigRune, and it writes them into the settings of all your harnesses.

## Choose a setting

1. Open **Deploy → Config**. Each cell shows what a harness has now.
2. Choose a value under **Every harness**. To make one harness different, choose a value in its own cell.
3. Choose **Review changes**, read what changes in which file, and choose **Apply changes**.

![Settings, their shared value, and what each harness has](assets/config-light.png#only-light){ .preview loading=lazy }
![Settings, their shared value, and what each harness has](assets/config-dark.png#only-dark){ .preview loading=lazy }

From the terminal:

```bash
rigrune config set effort high            # every harness
rigrune config set approvals auto claude  # only Claude Code
rigrune config set telemetry off
```

Start a new session afterwards, because most harnesses read their settings only when they start. Each change is in **History**, where you can undo it.

If one of your harnesses is already set up as you like it, choose it under **Copy from**, or run `rigrune config copy claude`. Its settings become the ones for every harness.

## What you can choose

`rigrune config list` shows every setting with its values. **Default** leaves a setting to each harness. For a model, the app lists what the harness offers, and so does `rigrune harness models codex`. You can also type another name.

| Setting | Name in the file | Values | Harnesses without it |
| --- | --- | --- | --- |
| Model | `model` | A name, for each harness | Cursor |
| Effort | `effort` | `low`, `medium`, `high`, `xhigh`, `max` | OpenCode, Cursor, Antigravity, Gemini CLI, Kilo Code. Kiro needs a Claude or GPT model for it |
| Show thinking | `thinking` | `on`, `off` | OpenCode, Cursor, Kilo Code |
| Approvals | `approvals` | `plan`, `ask`, `edits`, `auto`, `all` | None, but [some lack a value](#approvals) |
| Sandbox | `sandbox` | `on`, `off` | OpenCode, Kilo Code |
| Network in sandbox | `network` | `on`, `off` | Claude Code, OpenCode, Cursor, Antigravity, Kilo Code, Grok |
| Web search | `search` | `on`, `off` | Cursor, GitHub Copilot, Antigravity |
| Skip ignored files | `gitignore` | `on`, `off` | Codex, OpenCode, Cursor, Antigravity, Kiro, Kilo Code |
| Credit in commits | `credit` | `on`, `off` | Codex, OpenCode, Antigravity, Gemini CLI, Kiro, Kilo Code, Grok |
| Telemetry | `telemetry` | `on`, `off` | OpenCode, Cursor, GitHub Copilot, Antigravity |
| Sessions online | `sharing` | `on`, `off` | All except OpenCode, GitHub Copilot and Kilo Code |
| Feedback surveys | `surveys` | `on`, `off` | All except Claude Code, Antigravity and Kiro |
| Memory | `memory` | `on`, `off` | OpenCode, Cursor, Antigravity, Kilo Code |
| Compact when full | `compact` | `on`, `off` | Codex, Cursor, GitHub Copilot, Antigravity, Gemini CLI, Grok |
| Checkpoints | `checkpoints` | `on`, `off` | Codex, Cursor, GitHub Copilot, Antigravity, Grok |
| Keep sessions | `keep` | A number of days, or `forever` | Codex, OpenCode, Cursor, GitHub Copilot, Antigravity |
| Update itself | `updates` | `on`, `off` | Cursor, Antigravity |
| Notifications | `notifications` | `on`, `off` | Cursor |
| Theme | `theme` | `auto`, `light`, `dark` | Codex, OpenCode, Cursor, GitHub Copilot, Kilo Code |
| Vim keys | `vim` | `on`, `off` | OpenCode, Kiro, Kilo Code |
| Tips | `tips` | `on`, `off` | OpenCode, Cursor, Kilo Code |
| Animations | `motion` | `on`, `off` | OpenCode, Cursor, GitHub Copilot, Kilo Code, Grok |
| Screen reader | `reader` | `on`, `off` | Codex, OpenCode, Cursor, Antigravity, Kilo Code, Grok |

A dash in the table means that the harness has no such setting. Point at it to see why, or where to choose it instead. RigRune never picks something close and calls it the same.

### Approvals

| Value | What a harness does |
| --- | --- |
| **Plan first** | Starts in plan mode and changes nothing until you agree. Not in Codex, Cursor, Kiro or Grok. |
| **Ask** | Asks before it edits a file or runs a command. |
| **Allow edits** | Edits files, and asks about commands. Codex runs the ones that stay in its sandbox. Not in Cursor, GitHub Copilot or Grok. |
| **Auto** | A model checks each step and asks about the risky ones. Not in OpenCode, Gemini CLI or Kilo Code. |
| **Allow all** | Never asks. Not in Gemini CLI, which allows this only when you start it with `--yolo`. |

[Permission rules](permissions.md) for single commands stay as they are.

!!! warning "Allow all and no sandbox"

    With **Allow all**, a harness edits files and runs commands without asking you. With **Sandbox** off, those commands can change every file that you can. The review says so for each harness.

In some harnesses, two settings depend on each other. Codex asks before every edit only in its read-only sandbox, so **Ask** and no sandbox don't go together. RigRune keeps the one that asks more, leaves the other out and says why.

On Linux, the sandboxes of Claude Code, Gemini CLI, Grok and Kiro need [bubblewrap](https://github.com/containers/bubblewrap).

## When a harness differs

Your harnesses still have their own settings, and you can change them there. If one no longer matches the config, its cell gets a dot. Select the cell to write the config's value again, or to keep the harness's own. **Review and write** does it for all of them.

```bash
rigrune config          # what is set, and which harnesses differ
rigrune config show codex
rigrune config apply    # write the config to the ones that differ
```

RigRune never writes on its own. **Take out of the config** or `rigrune config unset effort` makes RigRune forget a setting, and your harnesses keep what they have.

A project's own settings, settings from your company, and options such as `--model` still count more than these.

## The file

The config is `~/.local/share/rigrune/config.toml` in your library. `rigrune config edit` opens it in your editor, and then shows what changes in each harness.

```toml
effort = "high"
approvals = "edits"
telemetry = false
credit = false
keep = 90

[codex]
model = "gpt-6-luna"
effort = "medium"

[claude]
approvals = "auto"
```

A table has what is different in one harness: `claude`, `codex`, `opencode`, `cursor`, `copilot`, `antigravity`, `gemini`, `kiro`, `kilo` or `grok`.

To have the same config on every computer, [sync it through Git](sync.md#change-what-syncs).

## Where it goes

RigRune changes only the entries it needs, and keeps your comments and everything else in these files.

| Harness | Files |
| --- | --- |
| Claude Code | `~/.claude/settings.json` |
| Codex | `~/.codex/config.toml` |
| OpenCode | `~/.config/opencode/opencode.json` and `tui.json` |
| Cursor | `~/.cursor/cli-config.json`, for its command line only |
| GitHub Copilot | `~/.copilot/settings.json` |
| Antigravity | `~/.gemini/antigravity-cli/settings.json` |
| Gemini CLI | `~/.gemini/settings.json` |
| Kiro | `cli.json`, `sandbox.json`, `permissions.yaml` and `kiro_cli_theme.json` in `~/.kiro/settings/` |
| Kilo Code | `~/.config/kilo/kilo.jsonc` and `tui.json` |
| Grok | `~/.grok/config.toml` |

- **Claude Code** keeps the effort for each model. RigRune sets it for the current models and for the one you chose.
- **GitHub Copilot** doesn't use its saved effort with a model from your own provider, or its saved approvals with `-p`.
- **Cursor's** command line can switch to Grok. `cursor-agent` then follows the settings of Grok, so RigRune writes none for Cursor on that computer.
