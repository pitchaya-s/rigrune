# Discover and install

Open **Discover** to search for skills, agents, commands, hooks, MCP servers and Claude Code plugins. Choose **Install** to add a resource to **All resources**. Use the arrow beside **Install** to choose a collection, or open the result to review its contents first.

## Pick search sources

In **Settings → Workspace → Discover search sources**, enable the directories you want RigRune to query.

| Directory | Content | CLI selector |
| --- | --- | --- |
| skills.sh | GitHub skills | `skills.sh` |
| SkillsMP | Indexed skill folders | `skillsmp` |
| AgentSkills.in | Agent Skills directory | `agentskills` |
| Awesome Copilot | Skills that GitHub collects for Copilot. They work in any harness | `copilot` |
| Claude Code plugins | Anthropic's official and community plugin marketplaces | `plugins` |
| aitmpl.com | Claude Code agents, commands and hooks from one curated repository | `aitmpl` |
| claudeskills.info | Agents and commands from many GitHub repositories | `claudeskills` |
| MCP Registry | Public MCP servers. Searches names | `mcp` |
| GitHub MCP Registry | GitHub's own registry. Searches names and descriptions | `github` |
| Docker MCP Catalog | Servers that run in Docker containers, and remote ones | `docker` |

```bash
rigrune search frontend --hide-owned
rigrune search frontend --source skillsmp --page 2
rigrune search reviewer --source claudeskills
rigrune search review --source plugins
rigrune search documentation --mcp
rigrune recommend
```

![Discover showing six sample results for frontend with Install buttons](assets/discover-light.png#only-light){ .preview loading=lazy }
![Discover showing six sample results for frontend with Install buttons](assets/discover-dark.png#only-dark){ .preview loading=lazy }

Type at least two characters. Discover searches online after half a second without typing. Press **Enter** to search immediately. To restrict the results, choose **Skills**, **MCP servers**, **Agents**, **Commands**, **Hooks** or **Plugins** in the sidebar. The result names and counts here are examples.

Search results depend on enabled sources, their indexing and pagination. Duplicate matches and **Hide items in library** can reduce the total. Turn off that option to find skills that share a name with something you already have.

**For you** starts with what public projects with the technologies of [your projects](projects.md#how-rigrune-picks) use most and your library doesn't have, such as **17% with Better Auth**. RigRune finds these on your machine.

The rest comes from the enabled directories, by broad topics of what your harnesses load, or of your library when nothing is deployed. Favorites count more. `rigrune recommend` lists both.

## Review a repository

1. Open a skill. **What this can do** lists the scripts, commands and web addresses in its files. Choose a line to read it in its file, then read the rest of `SKILL.md`.
2. Check **From the same repo** for sibling skills. Expand the section for the full list. **Similar skills** helps find alternatives from other repositories.
3. Choose **Install**. You can organize the resource into a collection later.

Set **Related skills per section** in **Settings → Workspace** to change both preview lengths. The default is six.

### What this can do

RigRune reads every file you are about to install and lists what it finds. A warning sign marks what deserves a look first.

| Marked | Also listed |
| --- | --- |
| Code that is downloaded or decoded and then run, as in `curl … \| sh` | Files an agent could run |
| Places that hold passwords or keys, such as `~/.ssh`, `.env` or a browser's saved logins | Web addresses in scripts and commands |
| Text you can't see, such as invisible characters that spell something | MCP servers, and packages that have no fixed version |
| Sentences that tell the agent to hide something from you or ignore its rules | Commands that start with `sudo` |
| Commands that run on their own, from hooks and `` !`…` `` lines | Tools the agent may use without asking |
| Options that turn off permission prompts, and `allowed-tools` with any Bash command | |

An update shows only what the new version adds. **Import JSON** shows the same list for what you paste. In a terminal, `rigrune browse` ends with it, and `rigrune install` prints it and asks before it installs. Pass `--yes` to skip the question. Scripts aren't asked, and `rigrune browse --json` has the list under `can`.

The list comes from fixed rules on your computer. Nothing is sent anywhere, and no AI reads the files. A line can be harmless, such as a security guide that quotes a bad command, and a skill can do harm in a way the rules don't know. An empty list doesn't mean a skill is safe.

For a repository with several skills, browse first. Replace `OWNER/REPO` and `skills/example` with the repository and one returned folder.

```bash
rigrune browse OWNER/REPO
rigrune browse OWNER/REPO --path skills/example
rigrune install OWNER/REPO --path skills/example --group Frontend
rigrune imports
```

Use the same `--revision` on browse and install to select a specific commit. Omit `--group` to install without a collection.

Browsing and installing call the GitHub API. Sign in with `gh auth login` or set `GH_TOKEN` first, or GitHub stops answering after 60 requests an hour. See [Connect GitHub](install.md#connect-github-recommended).

## Install from a Claude Code plugin

A plugin is a repository folder with skills, agents, commands, hooks and MCP servers that belong together. RigRune installs its parts, so you can use them in every harness and leave out what you don't need.

1. In **Discover**, select **Plugins**, search, then choose **Open** on a result.
2. Everything in the plugin starts out selected. Clear what you don't want, or choose **Install** beside one item.
3. Choose **Review**, read the files, then **Install**.
4. Add its MCP servers one at a time with **Install** or **Set up**.

```bash
rigrune search review --source plugins
rigrune browse OWNER/REPO --plugin plugins/example
rigrune install OWNER/REPO --plugin plugins/example --group Review
```

Use `--plugin .` when the plugin is the whole repository. Search results from Anthropic's marketplaces open at the commit that Anthropic listed. RigRune doesn't show plugins that only have a language server, because other harnesses can't use them. For a plugin that needs its own files to run an MCP server, install the plugin in Claude Code instead.

## Install agents and commands

An agent or command is one Markdown file in Claude Code's format. Open a result to read the whole file before installing. If a command runs shell commands with `` !`…` ``, **What this can do** lists them. Those lines run with your permissions each time someone uses the command.

Browsing a repository lists Markdown files in folders named `agents` or `commands`, or one folder below them. Files inside a skill folder belong to that skill and are not listed separately. Pass the file's path to install it.

```bash
rigrune browse OWNER/REPO --path agents/reviewer.md
rigrune install OWNER/REPO --path agents/reviewer.md --group Review
```

The library keeps installed files in `agents/` and `commands/` folders, the same layout as a Claude Code plugin. A library folder you add yourself works the same way. [Deploying the collection](deploy.md#share-agents-and-commands-between-harnesses) links them for Claude Code and translates them for harnesses that use another format. Portable collections carry agents, commands and the files in an `instructions/` folder too.

## Install hooks

A hook is a JSON file in Claude Code's format, plus any scripts it runs. Open a result to read the file. **What this can do** lists each event with its command, and the scripts to read. Harnesses run a hook's commands with your permissions on the events it lists, without asking.

```bash
rigrune search format --source aitmpl
rigrune browse OWNER/REPO --path hooks/format.json --name format
rigrune install OWNER/REPO --path hooks/format.json --group Review
```

The library keeps each hook as `hooks/NAME.json`, as a Claude Code plugin does, and its scripts in `hooks/NAME/`. Commands find those scripts through `${CLAUDE_PLUGIN_ROOT}`, which RigRune replaces with the library folder when it deploys the hook. [Deploying the collection](deploy.md#share-hooks-between-harnesses) adds the hook to each harness in its own format.

A plugin's hooks come with the scripts they run and the files beside those scripts. RigRune names the hook after the plugin, because every plugin calls the file `hooks.json`. If a hook runs something that isn't in the repository, such as a program the plugin builds, RigRune says which file is missing and doesn't install the hook.

## Add an MCP server

Servers from the MCP Registry come in two forms. One with a web address has **Install**, or **Set up** when it needs a key. RigRune asks which [environment variable](deploy.md#servers-that-need-an-api-key) holds that key, and doesn't store it. One that runs on your computer has **Set up**, which opens its command and the variables it needs, with the publisher's description of each. RigRune runs it with `npx`, `uvx` or `docker`, so that program has to be installed. It keeps the version you added.

To add a server that isn't listed, [paste its command, URL or config](library.md#add-an-mcp-server).

Check who publishes a server and what project data it will receive before you add it. From the terminal, replace the example URL with the provider's HTTPS endpoint:

```bash
rigrune install-mcp docs https://example.org/mcp --group Frontend
```

To install everything that a project lists in its `apm.yml`, see [Set up a project](projects.md).

To make the resource available to a harness, add it to a collection and [deploy the collection](deploy.md).

## Update what you installed

Resources installed from GitHub stay at the commit you installed. Open **Discover → Updates** and choose **Check for updates** to compare each one with the latest commit. Only changes to its own files count. Open one to read the lines that change, then choose **Update**.

Its tags, collections and deployments stay as they are. Deployments keep the version they have until you [update them](deploy.md#update-a-deployment). RigRune doesn't replace files you edited in the library. Install the new version separately instead.

```bash
rigrune imports --check
rigrune browse OWNER/REPO --path skills/example --source IMPORT_PATH
rigrune install OWNER/REPO --path skills/example --source IMPORT_PATH
```

`IMPORT_PATH` is the `path` that `rigrune imports` lists.
