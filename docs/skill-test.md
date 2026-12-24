# Test a skill

A harness reads only the description of a skill until it decides to open it. If the description doesn't fit the way you ask, the skill never helps. **Test with prompts** shows which harnesses open a skill for which prompts.

![Three prompts tested in six harnesses, with the answer of one that didn't open the skill](assets/skill-test-light.png#only-light){ .preview loading=lazy }
![Three prompts tested in six harnesses, with the answer of one that didn't open the skill](assets/skill-test-dark.png#only-dark){ .preview loading=lazy }

## Run a test

1. Select a skill in the library, open its menu and choose **Test with prompts…**.
2. Write what you would ask, one prompt on each line. Leave out the name of the skill, because that gives it away. Add a prompt that the skill should stay out of, too.
3. Choose the harnesses. Those that have the skill in Home are already selected. The others get it for the test only.
4. Check the number of sessions and select **Start**.

Every prompt starts one session in every harness you chose, and **each one uses your quota there**. A session ends as soon as the skill is open, so most are short. **Stop** ends those that are running.

| Result | Meaning |
| --- | --- |
| Check mark | The harness opened the skill |
| Dash | It answered without the skill. Select the dash to read the answer. |
| Warning sign | The session failed, for example because you aren't signed in. Select the sign to read why. |

The same prompt can give another result the next time. Run a test again before you change a description because of a single dash.

## When a skill stays closed

- Say in the description what the skill does and when to use it, with the words you use yourself. "Fill in, merge and split PDF files. Use it for forms and scans" works better than "PDF helper".
- Look for another skill with a similar description. The harness may have opened that one.
- Remove `disable-model-invocation` from the top of the file if it's there. It means that only you can start the skill.

Then run the same test again.

## From the terminal

```bash
rigrune test pdf-forms "Fill in this form" "Merge these two files"
rigrune test pdf-forms "Fill in this form" --harness codex,claude
```

RigRune says how many sessions it will start and asks first. Add `--yes` in a script. **Ctrl+C** stops everything.

## What a session can do

Each session starts in an empty folder, with the model and the settings you normally use. It can read files, but it can't change them, run commands or use your MCP servers, whatever your settings allow. Two things stay as they are: your own hooks run, and Cursor can still open web pages.

The harness keeps these sessions in its history and counts their tokens. RigRune leaves them out of **Sessions** and **Last used**.

A test runs on the machine that is selected in the app, and uses the sign-ins there. From the terminal, add `--ssh NAME` for another [machine](machines.md).
