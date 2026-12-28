# Memory

Claude Code writes notes for itself while you work, such as how you like your commits or which port the API uses. It calls them [auto memory](https://code.claude.com/docs/en/memory), and keeps a separate folder of them for every project. **Sessions & memory → Memory** shows them all in one place, so you can correct what it got wrong, delete what is out of date, and give a good note to your other harnesses.

![Notes from two projects, with one open next to the list](assets/memory-light.png#only-light){ .preview loading=lazy }
![Notes from two projects, with one open next to the list](assets/memory-dark.png#only-dark){ .preview loading=lazy }

RigRune reads the notes where they are, in `~/.claude/projects/PROJECT/memory/`, and keeps no copy. They stay on this computer unless you [choose to sync them](#sync-notes-between-computers).

## Read, edit and delete

Search looks through the text of every note. You can also filter by project and by type, which is what Claude Code calls a note: about you, feedback, project or reference.

Select a note to read or edit it. RigRune shows what changes before it saves, and stops if Claude Code changed the note in the meantime. To delete a note, choose **Delete** and then **Undo** if that was a mistake. Every change is also in **History**.

From the terminal:

```bash
rigrune memory                       # list the notes of every project
rigrune memory list docker           # search them
rigrune memory show commit-rules
rigrune memory delete old-ports
rigrune undo
```

If two projects have a note by the same name, add the project, as in `storefront/commit-rules`. `rigrune memory edit NOTE` takes the new text on standard input.

## Keep the index short

When a session starts, Claude Code reads only `MEMORY.md`, an index with a line for each note, and opens a note when it needs it. It reads the first 200 lines or 25 KB of the index, whichever comes first. The rest is never seen.

- A strip above the list names each project whose index is longer than that. Choose **Open index** to shorten it, or delete notes you no longer need. Deleting a note removes its line too.
- **Not in the index** marks a note that has no line, so Claude Code doesn't know it exists. Choose **Add to index**, or run `rigrune memory index NOTE`.

If you change a note's description, its line changes with it. A line in other words stays as it is, and the review says so.

## Use a note in every harness

A note is only for Claude Code, in one project. If it holds everywhere, make it an instruction:

1. Open the note and choose **Add to instructions**.
2. Shorten the text if you like. It becomes part of files that are read in every session.
3. Choose **In every project** or only the note's own, and the harnesses that should follow it.
4. Choose **Review**, read which files change, and choose **Apply changes**.

```bash
rigrune memory use commit-rules                  # every harness you use
rigrune memory use commit-rules codex,gemini
rigrune memory use local-ports --here            # only in the note's project
```

Several harnesses read the same file, so RigRune picks as few files as it can and names every harness that reads each one. A file that already has the text stays as it is. **Delete the note afterwards** keeps Claude Code from reading the same thing twice.

The review mentions a few things you might not expect:

- **Stops reading** appears when a harness used another one's file because it had none of its own. OpenCode and Kilo Code read `CLAUDE.md` only until there is an `AGENTS.md`.
- **Left out** appears for Cursor when you choose every project. It keeps its rules for all projects in its settings and not in a file.

Start a new session afterwards. Grok reads a project's files only in a folder you trust.

## Sync notes between computers

Notes can go along when you [sync through Git](sync.md). This is off until you choose it, because notes can say private things and everyone who can open the repository can read them.

Turn on **Sync the notes Claude Code keeps about your projects** when you connect a repository, or later under **Change what syncs**. In the terminal:

```bash
rigrune sync connect OWNER/agent-setup --memory
```

RigRune recognizes a project by the address of its Git remote, so it can be in another folder on each computer.

- A note goes only to computers that have its project. The others leave it in the repository and say so.
- Notes for a project without a Git remote stay where they are.
- A note with something that looks like a secret stays on this computer, and so does its line in the index.
- A computer that lost its notes, or never had them, gets them back. It doesn't delete them anywhere else.

Notes changed on both sides are combined where they can be. Otherwise you choose a version, as with any other resource.

If you turned auto memory off, **Memory** still shows the notes from before and says that Claude Code doesn't use them now.

## Other harnesses

**Memory** shows only Claude Code's notes. These harnesses remember things too, in other ways:

| Harness        | Where it keeps them                                                                                                               |
| -------------- | --------------------------------------------------------------------------------------------------------------------------------- |
| Codex          | Files it generates itself. OpenAI [advises against editing them](https://learn.chatgpt.com/docs/customization/memories).          |
| Gemini CLI     | In [`~/.gemini/GEMINI.md`](https://geminicli.com/docs/tools/memory), which is an instruction file, so you find it in your library |
| GitHub Copilot | On GitHub                                                                                                                         |
| Grok           | In `~/.grok/memory-v2/`, if you turn it on. It's experimental. Browse and edit it with `/memory` in Grok.                         |
| Kiro           | In a database                                                                                                                     |
