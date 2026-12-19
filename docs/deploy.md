# Deploy and recover

An **assignment** connects a collection to a harness at one destination. The destination can be the user's home or a registered project on a particular machine.

## Choose links or copies

Open **Settings → Deployment** on the destination machine. The choice affects future skill deployments.

| Method | Behavior | Choose it when |
| --- | --- | --- |
| Live link | The target points at the source. Source edits are visible immediately. | You maintain one skill for several tools. |
| Copy | The target gets an independent snapshot. Refresh to distribute edits. | You want to review changes before a project receives them. |

The CLI equivalents are `rigrune deployment link` and `rigrune deployment copy`.

## Review a project deployment

1. Register the repository in **Settings → Projects**.
2. Open **Deploy & sync → Deploy**. Select the machine and project.
3. Select the cell where the collection meets the harness. Select more cells if needed.
4. Choose **Review**. Check paths, possible readers, exclusions and blocked changes for each machine.
5. Apply the reviewed changes and check each machine’s result. A failure on one machine leaves successful changes on the others in place.

![Deployment grid with Review demo staged for Codex at Home](assets/deploy-light.png#only-light){ .preview loading=lazy }
![Deployment grid with Review demo staged for Codex at Home](assets/deploy-dark.png#only-dark){ .preview loading=lazy }

The purple cell is a staged change. **Clear all** discards the selection before review. To target a repository instead of Home, select its project destination first.

For example, preview giving Claude Code the **Frontend** collection in the **shop** project for an hour.

```bash
rigrune switch Frontend --harness claude --project "$HOME/work/shop" --minutes 60
```

Repeat with `--apply REVIEW_TOKEN` using the returned `review` value. The desktop app or `rigrune expire` must process expired assignments. A time limit alone cannot remove files while neither is running.

!!! warning "An existing file blocks the change"
    Inspect both versions before proceeding. The `--adopt` option moves existing target skills into managed storage and creates live links. Review the proposed moves before applying.

## Share agents and commands between harnesses

Each harness keeps subagents and slash commands in its own format. When a collection reaches a harness that cannot read the original, RigRune writes a translation in that harness's format. The review lists each one as **Translate**.

| Harness | Agents in a project | Commands in a project |
| --- | --- | --- |
| Claude Code | `.claude/agents/NAME.md` | `.claude/commands/NAME.md` |
| Codex | `.codex/agents/NAME.toml` | Not supported |
| Gemini CLI | `.gemini/agents/NAME.md` | `.gemini/commands/NAME.toml` |
| GitHub Copilot | `.github/agents/NAME.agent.md` | Not supported |
| OpenCode | `.opencode/agents/NAME.md` | `.opencode/commands/NAME.md` |
| Kilo Code | `.kilo/agents/NAME.md` | `.kilo/commands/NAME.md` |
| Kiro | `.kiro/agents/NAME.json` | Not supported |
| Antigravity | `.agents/agents/NAME.md` | Not supported |
| Cursor | `.cursor/agents/NAME.md` | Not supported |

A Home destination uses each harness's home folder instead, such as `~/.codex/agents`. Agents and commands [installed from Discover](discover.md#install-agents-and-commands) are kept in Claude Code's format and translated the same way. Cursor and Grok already read Claude Code agents, so the review shows **Already read** and writes nothing for them.

A translation keeps the name, description and instructions. The review lists every other field it drops under **Not carried over**. When the original limits its tools or permissions, the review also warns **Tool limits removed**. The translated agent can use every tool the target harness allows. Add the limits again in the target's own format if you need them.

Commands translate between Claude Code, Gemini CLI, OpenCode and Kilo Code. `$ARGUMENTS` becomes `{{args}}` for Gemini CLI and back again. A command is blocked if it would run differently after translation, for example when it:

- runs shell commands with `` !`…` `` or `!{…}`
- includes files with `@{…}`
- uses numbered or named arguments such as `$1`

Translate those by hand, or clear the item in the member list to deploy the rest.

Each translation starts with a comment that points back to the original. Edit the original rather than the translation. A refresh then shows **Update translation**. If someone edits the translation directly, RigRune blocks the change instead of overwriting it. Disabling the assignment removes the translation.

## Share hooks between harnesses

A hook is a command a harness runs on an event, such as before a tool call or when a turn ends. RigRune lists each script as one hook, with every event that runs it. Hooks come from each harness's settings or hook folder, and from the `hooks/` folder of a library.

| Harness | Hooks in a project | At home |
| --- | --- | --- |
| Claude Code | `.claude/settings.json` | `~/.claude/settings.json` |
| Codex | `.codex/hooks.json` | `~/.codex/hooks.json` |
| Gemini CLI | `.gemini/settings.json` | `~/.gemini/settings.json` |
| Antigravity | `.agents/hooks.json` | `~/.gemini/config/hooks.json` |
| GitHub Copilot | `.github/hooks/NAME.json` | `~/.copilot/hooks/NAME.json` |
| Grok | `.grok/hooks/NAME.json` | `~/.grok/hooks/NAME.json` |
| Kiro | `.kiro/hooks/NAME.json` | `~/.kiro/hooks/NAME.json` |

RigRune also reads the hooks in Copilot's `settings.json`, at `.github/copilot/settings.json` in a project and `~/.copilot/settings.json` at home.

Where a harness keeps hooks in its settings file, RigRune adds its entries to that file and keeps the rest as it is, comments included. RigRune owns only the entries it added, so the harness can go on changing its other settings. Disabling the assignment takes those entries out again.

Each harness gets the hook in its own terms. Event and tool names change to the target's, so `PreToolUse` on `Bash` becomes `BeforeTool` on `run_shell_command` for Gemini CLI. The review lists:

- **Not carried over** for events and settings the target lacks. An event the target doesn't have is left out. Copilot ignores context added by a `SessionStart` hook, and Grok ignores context from `SessionStart` and `UserPromptSubmit` hooks, so the review says so.
- **Wider match** where the target can't match as narrowly. Kiro matches whole tool categories, so a hook on `Edit` runs for every write tool there.

A matcher written as a pattern can't be translated to Gemini CLI, Antigravity or Kiro, so the review blocks it.

Gemini CLI, Antigravity, Grok and Kiro send hooks different input from Claude Code's, or name their tools and arguments their own way. For them RigRune wraps the command in `rigrune hook run`. It translates the input, sets `CLAUDE_PROJECT_DIR`, and translates the command's answer back. Keep RigRune installed where it was when you deployed. If you move it, refresh the assignment.

Codex sends Claude Code's input but doesn't set `CLAUDE_PROJECT_DIR`. In a command for Codex, RigRune writes `${CLAUDE_PROJECT_DIR:-$PWD}` instead, which falls back to the folder Codex runs the hook in.

Some hooks need no copy:

- Cursor and Grok run the hooks in Claude Code's settings, and Copilot CLI runs a project's. The review shows **Already read** for them.
- A hook at home already runs in every project, so the same harness shows **Already read** in a project too. A second copy would run twice.
- Cursor runs Claude Code's hooks, so deploy to Claude Code instead.
- OpenCode runs hooks only as JavaScript plugins, and Kilo Code has none.

Most harnesses run a project's hooks only once you trust the folder. Codex also asks you to trust each new or changed hook in `/hooks` before it runs it.

## Refresh an assignment

After changing collection membership or a copied skill, check current assignments. Use the same project and harness as the original deployment.

```bash
rigrune assignments
rigrune switch Frontend --harness claude --project "$HOME/work/shop" --refresh
```

Use `--exclude RESOURCE_ID` to omit an item. Refresh keeps saved exclusions unless you pass `--reset-exclusions`. To remove an assignment, replace `--refresh` with `--disable`. Review and apply each operation separately.

## Recover after an interruption

If a connection drops, the machine may already have applied the change. In **Deploy & sync → Machines**, use **Check outcome** before retrying. The CLI equivalent is `rigrune outcome REVIEW_TOKEN` on that machine.

For a completed operation, open **History** and inspect the latest restore point. Run `rigrune history` and check the title and affected paths. Only use `rigrune restore HISTORY_ID` if you intend to restore that operation. A history ID and a preview token serve different purposes.
