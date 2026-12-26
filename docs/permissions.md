# Permission rules

Stop your coding agents from running a command such as `git push --force`, or have them ask you first. Every harness has rules for this, and each one writes them differently. RigRune writes one rule for all of them.

## Add a rule

1. Open **Deploy & sync → Permissions** and choose **Add rule**.
2. Enter the start of a command, such as `git push`. The rule covers whatever comes after those words.
3. Choose **Block** or **Ask first**, and the harnesses that get the rule.
4. Choose **Review**, read which files change, and choose **Apply changes**.

From the terminal:

```bash
rigrune permissions block "git push --force"
rigrune permissions ask "npm publish" claude codex
```

Without harness names, the rule goes to every harness you use that is set up on this computer. Start a new session afterwards, because a harness may read its rules only when it starts.

![Commands and what each harness does about them](assets/permissions-light.png#only-light){ .preview loading=lazy }
![Commands and what each harness does about them](assets/permissions-dark.png#only-dark){ .preview loading=lazy }

## See what your agents run

**Commands agents ran**, below the rules, has what your harnesses ran in the last 30 days: how each command starts, how often it ran, when it last did, and in which harnesses. It opens with the risky ones, such as those that delete files, publish something or reach another computer. The ones without a rule come first. Choose **Block** or **Ask first** next to a command to make a rule for it. **All** lists every command.

```bash
rigrune permissions ran            # the risky ones
rigrune permissions ran codex --all
```

RigRune reads the session logs that harnesses keep on your computer. It looks inside scripts, pipes and `bash -c`, leaves out the rest of each command, and saves nothing. A command appears only if its harness wrote a log, so an empty list doesn't mean that nothing ran.

## Rules you wrote yourself

These are in the table too, as long as they are about the start of a command. An arrow means that a rule for a shorter command decides, as a rule for `git` does for `git push`.

!!! warning "Rules prevent accidents. They aren't a wall."

    A harness compares the start of a command with the rule. An agent that writes the same thing another way, such as `git -C . push`, or puts it in a script, gets past it. For anything that must not happen, take away the access itself: protect the branch, or use a token that can't publish.

## If you start a harness with everything approved

Most harnesses have an option that approves every command, such as `--dangerously-skip-permissions` in Claude Code. Commands you block stay blocked in all of them. **Ask first** depends on the harness:

- Claude Code and Gemini CLI still ask.
- Codex refuses the command.
- Antigravity, Grok, Kilo Code, Kiro and OpenCode run it without asking. Use **Block** if that matters.

## Change, copy or remove a rule

Select a cell to change one harness. The menu next to a command changes every harness at once, or removes the rule.

```bash
rigrune permissions                      # list the rules
rigrune permissions copy claude          # give your other harnesses Claude Code's rules
rigrune permissions remove "npm publish"
```

Each change is in **History**, where you can undo it.

RigRune never copies rules that _allow_ a command. In some harnesses an allowed command also runs outside the sandbox, so allow it in the harness itself.

## Where each harness keeps its rules

| Harness        | File                                                   | Notes                                                                                                                           |
| -------------- | ------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------- |
| Claude Code    | `~/.claude/settings.json`                              |                                                                                                                                 |
| Codex          | `~/.codex/rules/rigrune.rules`                         | A file of RigRune's own. Your other rule files stay as they are.                                                                |
| OpenCode       | `~/.config/opencode/opencode.json` or `opencode.jsonc` | The last matching rule decides, so RigRune puts the new one in the right place among yours.                                     |
| Cursor         | `~/.cursor/cli-config.json`                            | Only Cursor's command line follows these rules. It can block a command but not ask first. Run it once so that the file exists.  |
| GitHub Copilot | None                                                   | Start it with `--deny-tool 'shell(git push)'` instead.                                                                          |
| Antigravity    | `~/.gemini/antigravity-cli/settings.json`              |                                                                                                                                 |
| Gemini CLI     | `~/.gemini/policies/rigrune.toml`                      | A file of RigRune's own.                                                                                                        |
| Kiro           | `~/.kiro/settings/permissions.yaml`                    |                                                                                                                                 |
| Kilo Code      | `~/.config/kilo/kilo.jsonc`                            | Works like OpenCode.                                                                                                            |
| Grok           | `~/.grok/config.toml`                                  | Also follows the rules in Claude Code's settings. It compares letters rather than words, so a rule for `rm` covers `rmdir` too. |

Cursor's command line can switch to Grok. `cursor-agent` then starts Grok and follows its rules, so RigRune adds no rules for Cursor on that computer.

These are the rules for your whole account on this computer. RigRune doesn't change the rules in a project.

## When a harness is left out

RigRune works out what a harness would decide after the change. If the answer isn't the one you chose, it leaves that harness out and the review says which rule is in the way. For example, a rule that blocks `git` can't be combined with one that asks first about `git push`. Change the other rule in the file the review names, then try again.
