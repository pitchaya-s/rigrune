# Usage and budgets

Open **Usage & accounts → Usage** and choose the machine and time window you want to investigate. Start with the daily chart, then group by model or project to identify the source of a spike.

![Seven days of sample input and output tokens split between Codex and Claude Code](assets/usage-light.png#only-light){ .preview loading=lazy }
![Seven days of sample input and output tokens split between Codex and Claude Code](assets/usage-dark.png#only-dark){ .preview loading=lazy }

In this example, two harnesses logged 406.5K tokens across 14 sessions. The dash under **Estimated cost** means no estimate is available. Open **Budgets** to set prices.

## Read the numbers

| Measure | What it tells you |
| --- | --- |
| Token usage | Activity RigRune can read from supported local harness records for the chosen period. |
| Estimated cost | Cost calculated for models with prices. Missing prices can leave part of the activity unpriced. |
| Account limit | A quota window and reset time reported by a provider, when available. |

A successful sign-in does not guarantee access to quota data. A missing limit means the provider or integration did not return one. Token totals alone cannot establish a remaining subscription balance.

## Investigate a busy day

The CLI uses UTC and defaults to seven days. Compare one machine first, then include other registered machines.

```bash
rigrune usage --days 14 --by day
rigrune usage codex --month --by project
rigrune usage --by model --rows
rigrune usage --all-machines --by machine
rigrune accounts --status quota --sort reset
```

If a harness is missing, check **Settings → Harnesses**. Explicit harness arguments override the default report selection. Look for usage records on the machine where the tool ran.

## Set a spending alert

This example sets a monthly budget of 50 USD and an 80% threshold. The alert appears at 40 USD of priced usage. It does not stop the harness or enforce a provider spending cap.

```bash
rigrune budget set 50 --threshold 80
rigrune budget show
```

Use the exact model identifier from the model report. The following rates are illustrative USD amounts per million tokens. Substitute your provider's input, output and cached rates.

```bash
rigrune budget price example-model --input 2 --output 8 --cached 0.5
rigrune budget unprice example-model
```

Set `rigrune budget set 0` to disable the monthly cost limit. Reload an open desktop window after changing shared preferences from the CLI.
