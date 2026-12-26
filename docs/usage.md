# Usage and budgets

Open **Usage & accounts → Usage** and choose the machine and time window you want to investigate. Start with the daily chart, then group by model or project to identify the source of a spike.

![Seven days of sample input and output tokens split between Codex and Claude Code](assets/usage-light.png#only-light){ .preview loading=lazy }
![Seven days of sample input and output tokens split between Codex and Claude Code](assets/usage-dark.png#only-dark){ .preview loading=lazy }

In this example, two harnesses logged 406.5K tokens across 14 sessions. **Estimated cost** uses public list prices for the two models. It is an estimate of API-rate cost, not a bill.

Open **All harnesses** to select one or more harnesses. The chart and totals update with each selection. Choose **All harnesses** again to clear the filter.

Choose a preset, or click the dates beside it to pick a range on the calendar: click the first day, then the last. Arrow keys move by day and Page Up or Page Down by month. The menu shows the matching preset or **Custom**. You can select any period within the last 366 days. Both endpoints count, and dates use UTC.

Choose **Daily** or **Weekly** on the chart for any date range. RigRune remembers your choice on this device. Weekly bars group tokens into seven-day intervals starting on the first selected date. Hover over a bar to see its dates or choose **Group by → Day** for daily totals. History depends on the logs each machine retains.

## Read the numbers

| Measure | What it tells you |
| --- | --- |
| Token usage | Activity RigRune can read from supported local harness records for the chosen period. |
| Estimated cost | Cost the harness recorded, or tokens multiplied by the model's rate. Writing to the cache costs more than other input, and Claude Code mostly pays the higher rate for keeping it an hour. Models without a rate are left out. Subscription plans are not measured. |
| Account limit | A quota window and reset time reported by a provider, when available. |

**Accounts** shows when each limit is back, whether it will last until then, and [how it refilled before](accounts.md#limits-and-resets).

A successful sign-in does not guarantee access to quota data. A missing limit means the provider or integration did not return one. Token totals alone cannot establish a remaining subscription balance.

## Investigate a busy day

The CLI uses UTC and defaults to seven days. Use `--days` for any window from 1 to 366 days including today. Compare one machine first, then include other registered machines.

```bash
rigrune usage --days 14 --by day
rigrune usage codex --month --by project
rigrune usage --by model --rows
rigrune usage --all-machines --by machine
rigrune accounts --status quota --sort reset
```

A project is a Git repository. Sessions in its subfolders and in its worktrees count toward it, even after a worktree in `.claude/worktrees` is deleted. A folder outside a repository is its own project.

If a harness is missing, check **Settings → Harnesses**. Explicit harness arguments override the default report selection. Look for usage records on the machine where the tool ran.

## See what loads before you type

Every skill, agent and instruction file adds text to the start of each session. Open **Usage & accounts → Context** to see how much, for each harness, in Home or in a project. Select a harness to list what it loads, largest first, and select a row to open it in the library. Plugins aren't in the library, so their rows don't open.

The numbers are estimates at about four characters per token.

| Resource | What counts |
| --- | --- |
| Skills, agents, and commands in Claude Code and Grok | The name and description. Codex 0.176 and later lists skills by name and location only, unless you set `omit_skill_descriptions = false`. If two folders have a skill by the same name, only Codex counts both. |
| `CLAUDE.md`, `AGENTS.md` and rules that always apply | The full text, with files a `CLAUDE.md` imports |
| Plugins of Claude Code that are on for every project | The name and description of each skill, agent and command in them, added up in one row. Turn a plugin off with `/plugin` in Claude Code. |
| MCP servers | Not counted, because each server decides what its tools add. **Test connection** on the **MCP servers** page shows an estimate. |

Skills that you turned off in Codex or Claude Code, or that only you can start there, count nothing. A skill with `disable-model-invocation: true` counts nothing in Claude Code, Cursor, GitHub Copilot, Grok and Antigravity. The other harnesses ignore that line and list the skill anyway.

The harness's own prompt isn't included.

```bash
rigrune context claude
rigrune context --project shop
rigrune context --unused
```

## Find what you no longer use

**Last used** in the library shows when a harness last used a skill, agent, command or MCP server. **Unused** appears in the sidebar when something loads in every session and has no recorded use in the last 30 days. From there you can delete it, or [keep it only where you use it](#keep-skills-only-where-you-use-them).

RigRune reads this from the session logs harnesses already keep on that machine. It looks back 30 days, because Claude Code deletes older sessions by default. The app counts days in your time zone, and the terminal shows dates in UTC.

| Used by | Recorded |
| --- | --- |
| Claude Code, Gemini CLI, Grok and Kilo Code | Skills, agents, commands and MCP servers |
| Antigravity, Codex, Cursor, GitHub Copilot, Kiro and OpenCode | Skills, agents and MCP servers |

- Antigravity, Codex, Cursor and Grok open a skill's `SKILL.md` to use it, so reading the file counts, once a day in each session.
- An agent counts each time another agent starts it, and once for a session that runs as that agent.
- OpenCode doesn't record the names of commands you type, and `kiro-cli --v2` doesn't record the names of skills you type.
- RigRune shows the uses it finds in Cursor's transcripts, but never lists anything as unused in Cursor, because not everything about their format is known.

Skills, agents and commands that changed in the last 30 days are never listed as unused.

## Keep skills only where you use them

Nine of the ten harnesses read `~/.agents/skills`, and five read `~/.claude/skills`. A skill that you use in one of them loads in the others too. RigRune can move it into its library and deploy it only where you want it.

1. Open **Unused** in the sidebar and select **Clean up skills…**.
2. Check the table. A tick means the harness keeps the skill. Ticks start where a harness used it in the last 30 days, or where a collection already deploys it. Clear the box before a skill to leave that one alone.
3. Select **Review**, then **Apply changes**.

```bash
rigrune cleanup                          # what there is to clean up
rigrune cleanup --unused                 # the skills no harness used
rigrune cleanup design --keep codex,claude
```

- The skills you keep join the collection **Kept skills**, which deploys them. Use `--into` to name another one.
- A skill without a tick stays in the library, where no harness loads it. Deploy it again whenever you need it.
- Some harnesses read another one's folder. A dash in the table marks a harness that still gets a skill that way.
- Collections that already deploy a skill keep working. Links to it in other harnesses' folders go away.
- RigRune leaves out a skill that is in the own folder of a harness that keeps it, belongs to a folder you added, or is linked from a project.
- `npx skills update` would install a skill again after it moved, so RigRune takes it off that list in `~/.agents/.skill-lock.json`. It then no longer gets updates from there.
- One undo puts every folder, link and list back.

## Set a spending alert

This example sets a monthly budget of 50 USD and an 80% threshold. The alert appears at 40 USD of priced usage. It does not stop the harness or enforce a provider spending cap.

```bash
rigrune budget set 50 --threshold 80
rigrune budget show
```

## Model rates

RigRune ships list prices for Anthropic, OpenAI, Google and xAI models, taken from the [LiteLLM price list](https://github.com/BerriAI/litellm/blob/main/model_prices_and_context_window.json) (MIT licence). **Budgets → Model rates** shows them in grey with the date they were taken. A model matches when its ID is the same, ignoring a provider prefix such as `openai/` and a release-date suffix such as `-20250929`.

Set your own rate when you pay a negotiated price, use a reseller, or run a model the list does not include. Your rate replaces the list price for that model. If the list charges extra for writing to the cache, the same share is added to your rate. Rates are USD per million tokens; the values below are illustrative.

```bash
rigrune budget price example-model --input 2 --output 8 --cached 0.5
rigrune budget unprice example-model
```

`unprice` removes your rate, and the list price applies again.

Set `rigrune budget set 0` to disable the monthly cost limit. Reload an open desktop window after changing shared preferences from the CLI.
