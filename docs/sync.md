# Sync through Git

Keep your collections in a private Git repository, and every computer you connect can have the same skills, agents, commands, hooks, instructions and MCP servers. It works for a team too: one repository holds the setup, and everyone gets its changes.

RigRune has no server for this. It uses the Git on your computer and the sign-in you already have.

## Connect the first computer

1. Make an empty private repository. With the GitHub CLI, that is `gh repo create agent-setup --private`.
2. Open **Library → Git sync** and choose **Connect repository**. Enter `OWNER/NAME` for a repository on GitHub, or any `https://` or SSH address.
3. Choose the collections to send. **All collections** includes the ones you make later.
4. Read the review, then choose **Send**.

From the terminal:

```bash
rigrune sync connect OWNER/agent-setup
```

!!! warning "Keep the repository private"

    Everyone who can open the repository can read what you send, and everyone who can change it can change what your agents are told to do. RigRune holds back resources that look like they contain a secret, but [no filter finds every one](privacy.md#secrets).

If the repository asks you to sign in, set that up with Git first. For GitHub over `https://`, run `gh auth login` and then `gh auth setup-git`.

## Add another computer

Connect the same repository there. Its collections arrive in the library, and nothing is deployed yet. If a collection is in Claude Code and Codex on the first computer, RigRune offers **Deploy here too**, which opens the usual [deployment review](deploy.md).

When both computers already have a collection by the same name, syncing brings its resources together.

## Sync your changes

Choose **Sync** next to the repository, or run `rigrune sync`. RigRune never syncs on its own. You first see what comes from the repository and what goes there. Select a change to open it: a resource shows the lines that differ, and a collection shows the resources that go in or out, a new icon and the harnesses it is deployed to.

![A sync review with an open collection, its two new resources, and the lines of a new skill](assets/sync-light.png#only-light){ .preview loading=lazy }
![A sync review with an open collection, its two new resources, and the lines of a new skill](assets/sync-dark.png#only-dark){ .preview loading=lazy }

A changed resource is updated where it is, so harnesses that link to it have the new version at once. If a deployment uses copies, or its collection gained or lost a resource, choose **Review updates** afterwards.

Read new hooks and MCP servers before you deploy them. They run commands on your computer.

### Hold changes back

Every change in the review has a checkbox. Untick one to leave it out, in either direction. The rest syncs, and the change stays on hold in later syncs until you tick it again. The page says how many changes are waiting.

Untick a collection to hold it with every change in it. Open it to choose single resources. The checkbox above a list is for everything in that direction.

```bash
rigrune sync --hold release-notes
rigrune sync --hold Frontend
rigrune sync --unhold all
```

In the terminal, the name of a collection holds every change in it. You can also answer `h` when `rigrune sync` asks whether to go on. What you hold is remembered on this computer only.

### When both sides changed

Changes to different resources are combined. If the same resource changed on both sides, RigRune shows the two versions and asks which one to keep. In the terminal, answer with a name or `all`:

```bash
rigrune sync --keep review --replace release-notes
```

`--keep` takes the version on this computer, and `--replace` takes the repository's.

### Undo a sync

Changes to files on this computer are in **History**, where you can undo them. The next sync then offers to send your version back. In the repository, everything a sync sends is one commit, so you can go back with Git.

## Change what syncs

Open the menu next to the repository and choose **Change what syncs**.

- **Some** sends only the collections you pick, and changes to those already in the repository.
- **None** only gets changes. Use it for a team's repository that you can read but not change.
- **Suggest the same harnesses on other computers** records where your collections are deployed, such as **Deployed to Codex** in the review. Turn it off to leave that out.
- **Sync the config for every harness** keeps the [config](config.md) the same on your computers. A new version goes into your harnesses only when you write it in **Config**. Two computers can change different settings, and both changes stay.
- **Sync the notes Claude Code keeps about your projects** is off until you choose it. [Memory](memory.md#sync-notes-between-computers) says which notes go where.

You can connect several repositories, such as your own and your team's. A collection syncs with one of them, and so do your notes and your config.

**Disconnect** stops syncing. Your collections stay on this computer and in the repository.

## What is in the repository

| Path | What it holds |
| --- | --- |
| `skills/NAME/` | Skills, with all their files |
| `agents/NAME.md`, `commands/NAME.md` | Agents and slash commands |
| `hooks/NAME.json`, `hooks/NAME/` | Hooks and their scripts |
| `instructions/NAME.md` | [Instructions that you share between harnesses](deploy.md#share-instructions-between-harnesses) |
| `.mcp.json` | MCP servers |
| `memory/HOST/OWNER/NAME/` | Claude Code's notes about the project with that address, if you sync them |
| `rigrune.toml` | The config for every harness, if you sync it |
| `rigrune.json` | Which collection each resource is in, with colors, icons and tags, and which commit on GitHub it is from |

You can edit these files and commit them as in any other repository. A resource that no collection lists goes into the only collection there is, or into one named after the repository. RigRune leaves other files alone, such as a `README.md`.

Two skills from different repositories can both be called `review`. The second one gets a folder with the repository it is from, such as `skills/review--acme-tools/`, and is still called `review` in your library.

Skills from GitHub can [update](discover.md#update-what-you-installed) on every computer, wherever you installed them first. An update that you sync from one computer counts as the installed version on the others.

### MCP servers that start from a full path

A server can start from a program in your home folder. The repository then has `${HOME}`, as in `${HOME}/tools/docs-server`, and every computer fills in its own home folder. The same goes for the server's arguments. When your PATH finds the program, the repository has only its name. Other full paths, such as `/opt/tools/docs`, sync as they are.

RigRune syncs how the server starts, not the program. If the program isn't on this computer, the review and the server's details say so, and [the test before deploying](deploy.md#test-before-deploying) does too. Update RigRune on every computer that syncs, because versions before 0.1.0-beta.9 skip these servers.

A collection that you share with other people is stricter. There, a server has to start from a program on your PATH.

### Large libraries

A skill can have 16,384 files and 256 MB, with up to 32 MB in one file. There is no limit for the whole repository, but a host can have one: GitHub takes [2 GB in one push](https://docs.github.com/en/get-started/using-git/troubleshooting-the-2-gb-push-limit). The first sync of thousands of skills takes a few minutes. Later ones only send what changed.

## What stays on each computer

- Resources that aren't in a collection, and collections you didn't choose
- The instruction files of a harness or project, such as `~/.claude/CLAUDE.md`. Those in the `instructions/` folder of a source sync like any other resource, from version 0.1.0-beta.9 on. An older version leaves them alone in the repository.
- The notes Claude Code keeps about your projects, unless you choose to sync them
- What each harness has in its own settings files
- Resources with something that looks like a secret. The review lists them under **Stays on this computer** with the reason. An MCP server can [refer to an environment variable](deploy.md#servers-that-need-an-api-key) instead. Unchanged skills from a public GitHub repository are sent, because everyone can read them already. Most have example keys or tests in them.
- Settings of an MCP server that only its harness reads. The server syncs without its timeouts, so set those again on the other computer if it needs them. A [shared server](shared-mcp.md) syncs without all of them. A server that isn't shared stays behind if it has others, such as a list of tools it may not use.
- Resources with the same name and different content, when they are not from different repositories. Keep one of them in your collections.
- Projects, deployments, settings, sign-ins and usage
