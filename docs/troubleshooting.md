# Troubleshooting

## My skill is missing

Check the selected machine, clear search and scope filters, then press **F5**. If **Scan notices** appears at the bottom of the sidebar, open it. Verify that the skill folder contains a readable `SKILL.md` and that its parent is in [Resource folders](library.md#choose-what-to-scan).

![Scan notices reporting permission denied for a sample SKILL.md](assets/troubleshooting-light.png#only-light){ .preview loading=lazy }
![Scan notices reporting permission denied for a sample SKILL.md](assets/troubleshooting-dark.png#only-dark){ .preview loading=lazy }

The example shows a file RigRune could not read. Check the path as the same user who runs RigRune. Verify that the file is readable and that each parent directory permits access. Then rescan.

## A repository fails to import

Browse the repository and select the exact folder containing the skill. The skill manifest must be UTF-8 text. If a repository contains several skills, inspect the selected folder instead of treating the entire repository as one skill.

## Search returns fewer items than expected

Check [enabled sources](discover.md#pick-search-sources) and **Hide items in library**. Search one directory at a time and inspect any source errors. For SkillsMP and AgentSkills.in, try a second page. In the CLI, a search without a source queries enabled skill directories. Use `--mcp` for MCP servers.

## GitHub rate limit reached

GitHub allows 60 unauthenticated API requests an hour, and browsing large repositories uses them quickly. Sign in with the GitHub CLI or set `GH_TOKEN`, then retry. See [Connect GitHub](install.md#connect-github-recommended).

```bash
gh auth login
gh auth status
```

If you're already signed in, check the selected machine. On an SSH machine, the token must be available there. A desktop app started from the applications menu doesn't see `GH_TOKEN` from your shell profile, but it does find your GitHub CLI sign-in.

## My deployed skill is out of date

Check whether it is a copy or a live link. For copies or changed collection memberships, [update the deployment](deploy.md#update-a-deployment). For links, verify the target path and whether the harness has reloaded its skills.

## My harness folders are links to my dotfiles

Skills, agents and commands behind a link appear once you [add the folder they come from](library.md#choose-what-to-scan). They keep the readers of the place that links to them, and you can deploy them to other harnesses.

RigRune also deploys through links. When a folder such as `~/.claude/skills` or all of `~/.claude` is a link, new skills, agents and commands go into the folder it leads to. When a settings file such as `~/.codex/config.toml` is a link, RigRune edits the file it leads to. The links stay as they are. The review shows the real path and its Git repository under **Linked folder** or **Linked file**, so you know where to commit the change.

Two harnesses can have folders that lead to the same place, such as `~/.claude/skills` and `~/.agents/skills`. They share one copy, which stays until you remove it from both.

RigRune still stops in a few cases, and the message says which:

- A link in a project leads outside that project. A repository from someone else could use one to reach your own files.
- The file belongs to another account or is read-only, as with Home Manager's links into the Nix store. Change those settings where they are generated.
- Two harnesses lead to the same settings file in one review. Review them one at a time.

## My harness keeps its files somewhere else

If you moved a harness's folder with a setting such as `CLAUDE_CONFIG_DIR`, `CODEX_HOME`, `COPILOT_HOME`, `GROK_HOME` or `KIRO_HOME`, tell RigRune once on each computer. Open **Settings → Home directories**, or run:

```bash
rigrune root .claude ~/work/claude
```

RigRune then finds, deploys, blocks commands and counts usage there. When the setting is in its environment, a scan notice says so. The desktop app doesn't see settings from your shell profile if you start it from the applications menu.

Only the harness itself follows such a setting. Cursor, Grok, OpenCode and Kilo Code read `~/.claude/skills`, but not a folder that `CLAUDE_CONFIG_DIR` names, so RigRune deploys to them separately. To share one folder with all of them, make `~/.claude` a link to it instead.

## Sign-in opens the wrong account

Check the selected machine, then verify the identity under **Show harness details**. Close running sessions and reopen the harness. Check for a custom configuration directory or a separate IDE login. For interrupted changes, follow [switch recovery](accounts.md#recover-an-interrupted-switch).

## A signed-in account has no limit

Check whether the provider exposes quota windows for that harness. A provider name or local token count cannot establish the balance. See [Usage and budgets](usage.md).

Claude Code shows its quota only inside a folder you have trusted. RigRune reads it from the first trusted project it finds, with Claude's customizations turned off. If you have never trusted one, the account says so. Open Claude Code in any project, accept the trust prompt, then refresh.

## The browser refuses a change

If the terminal says **READ ONLY**, stop the session with **Ctrl+C** and run `./start` to enable changes. Open the new local URL. An old tab can hold an expired session key.

## SSH reports a missing command or an unconfirmed change

If the message says that machine runs an older RigRune, update it there. Compare the versions with `rigrune machine status lab` and `rigrune --version`. For a machine added by address, `rigrune machine update lab` installs the version of this computer there. If you connect through your own SSH alias, make sure a non-interactive shell there can find `rigrune`. If a reply was lost during deployment, [check the outcome](deploy.md#recover-after-an-interruption) before submitting it again.

## What should I include in a bug report?

Include the RigRune version, Linux distribution or macOS version, interface, affected harness version, steps and sanitized error text. Redact account names, private paths and hostnames. Keep login codes, browser session URLs, sign-in files and raw scan output private.
