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
