# Runs and subagents

`rigrune run` starts a harness with a collection that it has for that one run. Nothing is deployed, so your other sessions stay as they are. Use it for skills and MCP servers you rarely need, to try a collection before you deploy it, or to let one agent hand a task to another.

```bash
rigrune run codex --with Research
```

Codex opens as it always does, with your settings, sign-in and permissions, and also has what is in **Research**. When you leave it, the additions are gone.

Repeat `--with` to add more. It takes collections and single resources. Options for the harness itself go after `--`:

```bash
rigrune run claude --with Research --with arxiv -- --model opus
```

RigRune says what it added, and names anything the harness can't use. What the harness has already isn't added twice.

## Ask one question

With `-p`, the harness answers on standard output and exits. Use `-p -` to read a long prompt from a file or a pipe.

```bash
rigrune run codex --with Review -p "Review my last commit"
rigrune run claude --with Research -p - < task.md
```

Nobody can approve anything in such a run, so the harness refuses what your settings don't allow. Pass its own options after `--` to allow more, such as `-- --sandbox workspace-write` for Codex. Outside a Git repository, Codex also wants `-- --skip-git-repo-check`. The run uses your quota for that harness, and its exit code is the harness's own.

## When your limits are used up

`--or` names another harness to use when the first one has used up its limits. Repeat it for more. `--wait` waits until the limits reset, and then starts.

```bash
rigrune run codex --or claude --with Review -p "Review my last commit"
rigrune run claude --wait -p - < task.md
rigrune run codex --or claude --wait -p "Fix the failing test"
```

The last one takes Codex or Claude Code, whichever has room, and waits for the first one back if neither has. You can leave out `--with` when you use these options.

- What counts is what your plan includes. Credits that cost extra don't count as room.
- A harness that doesn't tell its limits counts as having room. A limit on one model, such as Claude's on Sonnet, doesn't count.
- While it waits, RigRune looks again every 15 minutes, because limits can refill early. Press Ctrl-C to stop.
- Options after `--` are for the harness you named first. Another one starts without them.
- RigRune looks only before it starts. A run that hits the limit halfway stops as it always does.

## Let agents use RigRune

`rigrune teach` gives your agents a skill about RigRune. They can then find, install and deploy resources for you, and start another harness as a subagent with a collection of its own.

```bash
rigrune teach
rigrune teach codex claude
```

In the app, open **Settings → Agents** and select **Add skill**.

This is an ordinary skill, one `SKILL.md` that comes with RigRune and explains its commands. RigRune puts it into a collection called **RigRune** and deploys that to your harnesses, as a link such as `~/.claude/skills/rigrune`. You review it first, and can remove it like any other deployment. An agent sees the name of the skill when a session starts, and opens it when your request fits. Nothing else is added to your prompts or settings.

Run `rigrune teach` again after you update RigRune to get the matching version.

Then ask for things in your own words:

- "Find a skill for filling in PDF forms and add it to my Documents collection."
- "Let Codex review this with my Review collection, then fix what it finds."
- "Which of my skills has no session used this month?"

Codex 0.176 and later chooses skills by name only, so mention RigRune there: "Use RigRune to have Claude Code review this."

An agent runs `rigrune` like any other command, so the permissions of its harness decide what it may do without asking you. The skill tells agents to show you a plan before they change harness files. That is guidance, not a lock. To be asked every time, run `rigrune permissions ask "rigrune deploy"`. See [Permission rules](permissions.md).

In its read-only sandbox, Codex can look things up with RigRune. For a change or a run it asks you to approve the command, and can remember your answer for commands that start the same way.

## What each harness gets

Every harness gets skills, agents and instructions unless the table says otherwise.

| Harness | Also gets | Left out |
| --- | --- | --- |
| Claude Code, Gemini CLI, Grok | Commands, MCP servers, hooks | |
| OpenCode, Kilo Code | Commands, MCP servers | Hooks |
| Antigravity, GitHub Copilot, Kiro | MCP servers, hooks | Commands |
| Cursor | MCP servers, hooks | Commands, instructions |
| Codex | MCP servers | Commands, hooks |

Claude Code, GitHub Copilot, Cursor, Codex and Antigravity take additions as options when they start. OpenCode and Kilo Code read them from one more settings folder. Gemini CLI, Grok and Kiro have no such option, so RigRune starts them with a private copy of their folder in Home that links to your own files. Sessions, sign-ins and other files they write still end up in your own folder.

The private files are in RigRune's data folder while the harness runs, readable only by you, and are deleted afterwards.

`rigrune run` starts harnesses on the computer you use it on. For another machine, run it there.
