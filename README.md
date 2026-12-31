<p align="center">
  <img src="ui/mark.svg" width="72" height="72" alt="">
</p>

<h1 align="center">RigRune</h1>

<p align="center">One library of skills and MCP servers for every coding agent you use, on every machine you use it on.</p>

<p align="center">
  <a href="https://claude.com/product/claude-code"><img src="docs/assets/harnesses/claude-code.svg" height="28" alt="Claude Code"></a>
  <a href="https://developers.openai.com/codex"><img src="docs/assets/harnesses/codex.svg" height="28" alt="Codex"></a>
  <a href="https://cursor.com"><img src="docs/assets/harnesses/cursor.svg" height="28" alt="Cursor"></a>
  <a href="https://geminicli.com"><img src="docs/assets/harnesses/gemini-cli.svg" height="28" alt="Gemini CLI"></a>
  <a href="https://github.com/features/copilot"><img src="docs/assets/harnesses/github-copilot.svg" height="28" alt="GitHub Copilot"></a>
  <a href="https://opencode.ai"><img src="docs/assets/harnesses/opencode.svg" height="28" alt="OpenCode"></a>
  <a href="https://antigravity.google"><img src="docs/assets/harnesses/antigravity.svg" height="28" alt="Antigravity"></a>
  <a href="https://kiro.dev"><img src="docs/assets/harnesses/kiro.svg" height="28" alt="Kiro"></a>
  <a href="https://kilo.ai"><img src="docs/assets/harnesses/kilo-code.svg" height="28" alt="Kilo Code"></a>
  <a href="https://docs.x.ai/build/overview"><img src="docs/assets/harnesses/grok.svg" height="28" alt="Grok"></a>
</p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme-deploy-dark.png">
  <img src="docs/assets/readme-deploy-light.png" alt="Everywhere, the deployment grid: collections of skills and MCP servers against ten coding agents, for this computer and a build server, with four staged changes waiting for review">
</picture>

Claude Code reads skills from `.claude/skills`, Codex from `.codex/skills` and `.agents/skills`, OpenCode from `.config/opencode/skills`, and each keeps MCP servers in its own config format. Use two agents on two machines and you end up copying folders by hand and losing track of which copy is current.

RigRune keeps one library and deploys it to each harness as links or copies, on this machine or over SSH. Every change is shown before it touches a file and can be rolled back.

## Install

**Linux.** [Download a package](https://github.com/pitchaya-s/rigrune/releases/tag/v0.1.0-beta.11) for x86-64 with glibc 2.39 or newer: `.deb`, `.rpm`, Arch `.pkg.tar.zst` or `.tar.gz`, with the desktop app or the command line only.

**With Cargo,** on Linux or a [Mac](docs/install.md#macos). Use a current stable Rust toolchain. On Linux, the desktop app also needs a C compiler and the WebKitGTK development files. The guide has the packages for [Fedora and Arch](docs/install.md#install-with-cargo).

```sh
sudo apt install build-essential libwebkit2gtk-4.1-dev   # Debian or Ubuntu
cargo install --locked --version 0.1.0-beta.11 --features desktop rigrune
rigrune
```

**Command line only,** which is all a remote machine needs:

```sh
cargo install --locked --version 0.1.0-beta.11 rigrune
```

The [installation guide](https://pitchaya-s.github.io/rigrune/install/) has the commands for each package, checksums, [Arch Linux](docs/install.md#arch-linux) and what works on a [Mac](docs/install.md#macos). Sign in with the [GitHub CLI](https://cli.github.com/) (`gh auth login`) or set `GH_TOKEN` so Discover isn't limited to 60 GitHub requests an hour. RigRune uses the token you already have and [never stores it](docs/install.md#connect-github-recommended).

New here? Start with [your first deployment](docs/quickstart.md).

## What it does

### Deploy anywhere

Stage a collection for any harness, project or machine. Before anything is written you see each link, copy and config edit, and you can undo it from History afterwards. When a different version is already there, compare the two and choose. Agents, commands and hooks are translated into each harness's own format, and one `CLAUDE.md` or `AGENTS.md` can serve them all. Save a set of deployments as a [profile](docs/deploy.md#switch-between-profiles) and switch between them.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme-places-dark.png">
  <img src="docs/assets/readme-places-light.png" alt="The deployment grid with every project on two machines, with a legend: on, update available, off, provided by another harness, already there and staged">
</picture>

### One library

RigRune scans the folders you already have and groups skills, MCP servers, agents, commands and hooks into collections. See which harnesses read each one and which ones you never use, and [clean up](docs/usage.md#keep-skills-only-where-you-use-them) where they only take up context.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme-library-dark.png">
  <img src="docs/assets/readme-library-light.png" alt="The library, listing skills, instructions and MCP servers with the harnesses that read each one, and the details of a skill">
</picture>

### Several machines

The same grid works for other machines over SSH. Compare two machines and copy what differs either way. Add a machine by address, or with a one-time code from `rigrune pair` when it has no SSH keys set up. The remote side needs only the CLI.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme-compare-dark.png">
  <img src="docs/assets/readme-compare-light.png" alt="Compare machines, listing what exists only on this computer, only on the build server, or differs between them">
</picture>

### Sync through Git

Keep your collections in a [private Git repository](docs/sync.md) and get them on a new laptop, or give a team the same setup. You review what comes in and what goes out.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme-sync-dark.png">
  <img src="docs/assets/readme-sync-light.png" alt="A sync review, with a new collection coming from a Git repository and one going to it">
</picture>

### Project setup

RigRune reads what a project uses, such as Next.js, Stripe or Prisma, and [suggests the skills and MCP servers](docs/projects.md) in your library that fit. The best ones come first, each with what it is for. Add them in one step, and only that project gets them.

A repository can also list what it needs in an `apm.yml`, the project file of Microsoft's Agent Package Manager. Whoever clones it gets the same skills, agents, commands and MCP servers in one step, at the same commits. RigRune writes the file from a collection too.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme-suggest-dark.png">
  <img src="docs/assets/readme-suggest-light.png" alt="A project with one collection deployed, and the skills and MCP servers that suit it best, each with what it is for. Two of them are staged for Codex and Claude Code">
</picture>

### Shared MCP servers

Several harnesses can use [one running MCP server](docs/shared-mcp.md) instead of starting their own, in one project or in all of them. See what is running and how much memory it takes, test the connection and list its tools.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme-mcp-dark.png">
  <img src="docs/assets/readme-mcp-light.png" alt="MCP servers, with the details of one that two harnesses share">
</picture>

### One config

[Choose a setting once](docs/config.md) and RigRune writes it into every harness, under the name and value it has there: effort, approvals, sandbox, telemetry, credit in commits, theme and 17 more. A harness can have a value of its own, and the table shows which ones differ.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme-config-dark.png">
  <img src="docs/assets/readme-config-light.png" alt="Config, a table of settings such as effort and approvals with one value for every harness and what each of ten harnesses has now">
</picture>

### Permission rules

[Block a command in every harness](docs/permissions.md), or have them all ask first. Each one writes these rules differently. RigRune writes them all from one place, and shows the ones you already have.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme-permissions-dark.png">
  <img src="docs/assets/readme-permissions-light.png" alt="Permissions, a table of commands such as git push --force and whether each of ten harnesses blocks them or asks first">
</picture>

### Sessions

[Search what was said](docs/sessions.md) in any of the ten harnesses, read it, and continue where it stopped.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme-sessions-dark.png">
  <img src="docs/assets/readme-sessions-light.png" alt="Sessions that mention a coupon, from three harnesses, with one open next to the list">
</picture>

### Memory

Claude Code writes notes for itself in every project. [Search and correct them](docs/memory.md) in one place, turn a good one into an instruction for every harness, and sync them between computers if you like.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme-memory-dark.png">
  <img src="docs/assets/readme-memory-light.png" alt="Memory, a table of notes from two projects with one open next to it">
</picture>

### Discover

Search directories of skills, agents, commands and hooks, Claude Code plugins, and three registries of MCP servers. Before you install, RigRune shows every file and flags the ones that could run code.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme-discover-dark.png">
  <img src="docs/assets/readme-discover-light.png" alt="Search results for frontend, mixing skills and MCP servers">
</picture>

### Skill tests

Write a few prompts and [see which harnesses open a skill](docs/skill-test.md) for them. When one doesn't, its answer shows why.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme-test-dark.png">
  <img src="docs/assets/readme-test-light.png" alt="A test of a skill, with three prompts against six harnesses. Cursor did not open it for one of them">
</picture>

### Usage and accounts

Token use and estimated cost come from the logs your harnesses already keep on disk, with an alert when you near a monthly budget.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme-usage-dark.png">
  <img src="docs/assets/readme-usage-light.png" alt="Token use for the last seven days, by day and by harness">
</picture>

See what each harness loads at the start of a session, before you type anything.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme-context-dark.png">
  <img src="docs/assets/readme-context-light.png" alt="Context, comparing the skills, agents and MCP servers that ten harnesses load in every session, by tokens">
</picture>

See which account each harness is signed in with, how much of its limits is left and whether that lasts until they reset, and switch between saved sign-ins. They are kept in your desktop keyring. [Limits and resets](docs/accounts.md#limits-and-resets) also shows when your limits refilled early, and the resets that OpenAI saved for you before they expire.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme-accounts-dark.png">
  <img src="docs/assets/readme-accounts-light.png" alt="All accounts, with the harness that uses each one and its five-hour and weekly limits">
</picture>

### Runs and subagents

[Start a harness with a collection](docs/run.md) that it has for one run, without deploying anything. With `-p` it answers and exits, so one agent can hand a task to another. With `--or` and `--wait`, it uses another harness or waits [when your limits are used up](docs/run.md#when-your-limits-are-used-up). `rigrune teach` shows your agents how.

```console
$ rigrune run codex --with Review
$ rigrune run claude --with Research -p "Which papers disagree with this one?"
$ rigrune run codex --or claude --wait -p "Fix the failing test"
```

### The command line

Everything is also available from `rigrune`. It shows the same changes and asks first.

```console
$ rigrune deploy Review codex gemini
$ rigrune config set approvals ask
$ rigrune permissions block "git push --force"
$ rigrune sessions coupon refresh
$ rigrune compare build-server
$ rigrune sync
$ rigrune usage
```

The [command reference](docs/commands.md) lists every command.

## Documentation

Read the guides at [pitchaya-s.github.io/rigrune](https://pitchaya-s.github.io/rigrune/).

## Privacy

RigRune has no account and no telemetry. It goes online only when you search, install, sync or check versions. [Network and privacy](docs/privacy.md) lists every host it contacts.

## Contributing

Harnesses change their file layouts and log formats without notice. If one stops working after an update, [report it](https://github.com/pitchaya-s/rigrune/issues/new?template=harness.yml).

See [CONTRIBUTING.md](CONTRIBUTING.md) for building, testing and refreshing screenshots. Report security issues privately as described in [SECURITY.md](SECURITY.md).

[MIT licence](LICENSE). Bundled model prices come from LiteLLM, see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
