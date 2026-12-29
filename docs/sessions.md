# Sessions

You fixed something like this a month ago, but was that in Codex or in Claude Code? **Sessions** has the sessions of all ten harnesses in one list. Search what was said in them, read a session, and pick it up where it stopped.

![Sessions that mention a coupon, with one open next to the list](assets/sessions-light.png#only-light){ .preview loading=lazy }
![Sessions that mention a coupon, with one open next to the list](assets/sessions-dark.png#only-dark){ .preview loading=lazy }

## Find a session

Enter words that you or the agent wrote. A session has to have all of them, in any order and in any message. Sessions with the words in their title come first, then the ones where a single message has them all. You can also choose harnesses above the list, and a project in the sidebar.

Select a session to read it. The arrows next to **Copy command** go from one match to the next.

The list has what people and agents wrote to each other. It leaves out tool calls and their output, the sessions of subagents, and sessions in which nobody wrote anything.

## Resume a session

**Resume** opens a terminal in the session's folder, where the harness continues with everything it knew. **Copy command** gives you the command for a terminal of your own. For a session on another machine, copy the command and run it there.

RigRune can't resume a session whose folder is gone, because harnesses look for a session by its folder.

## From the terminal

```bash
rigrune sessions                              # the latest ones
rigrune sessions login redirect               # with both words
rigrune sessions login --harness codex,claude --project .
rigrune sessions show 5e551a10                # read one
rigrune sessions show 5e551a10 redirect       # only the messages with this word
rigrune sessions resume 5e551a10
```

The start of an ID is enough. Agents that [know RigRune](run.md#let-agents-use-rigrune) can use these commands too, so you can ask one how you solved something before, even if that was in another harness.

## What RigRune keeps

To search quickly, RigRune keeps a copy of the messages in `sessions.db`, in its data folder on the same computer. Only your user account can read the file. [Passwords, keys and tokens](privacy.md#secrets) are taken out before anything is written to it, and nothing is sent anywhere. When a harness deletes a session, it leaves the copy the next time you open **Sessions**.

The first time takes longer, because RigRune reads every log once. After that it reads only what changed.

To turn this off and delete the copy, switch off **Search sessions** in **Settings → Privacy**, or run:

```bash
rigrune settings set sessions:search off
```

The harnesses' own logs stay as they are. They still have the secrets that RigRune left out, and some harnesses delete them after a while. Claude Code does so after 30 days, unless you change [`cleanupPeriodDays`](https://code.claude.com/docs/en/settings-reference#cleanupperioddays).
