<p align="center">
  <img src="ui/mark.svg" width="72" height="72" alt="">
</p>

<h1 align="center">RigRune</h1>

<p align="center">One library of skills and MCP servers for every coding agent you use, on every Linux machine you use it on.</p>

Claude Code reads skills from `.claude/skills`, Codex from `.agents/skills`, OpenCode from `.config/opencode/skills`, and each keeps MCP servers in its own config format. Use two agents on two machines and you end up copying folders by hand and losing track of which copy is current.

RigRune keeps one library and deploys it to each harness as links or copies, on this machine or over SSH. Every change is shown before it touches a file and can be rolled back.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/deploy-dark.png">
  <img src="docs/assets/deploy-light.png" alt="Deploy grid with collections as rows and harnesses as columns, showing enabled, staged and available sockets">
</picture>

## What it does

- **Library.** Scans the folders you already have and groups skills and MCP servers into collections.
- **Shared MCP (source builds).** [Reuse one local server](docs/shared-mcp.md) across agents in a project or across projects. Consolidate matching entries, test connections and inspect available tools.
- **Discover.** Searches directories of skills, agents, commands and hooks, and the MCP Registry. Before you install, it shows every file and flags the ones that could run code.
- **Deploy.** A grid of collections against harnesses and projects. Stage changes, review the exact file operations, apply, and recover if something is interrupted. Subagents, slash commands and hooks are translated into each harness's own format.
- **Machines.** The same grid for other machines over SSH. Add one by address, or with a one-time code from `rigrune pair` when it has no SSH keys set up. The remote side needs only the CLI.
- **Usage.** Token use and estimated cost from your harnesses' local logs, with a monthly budget alert.
- **Accounts.** See which identity each harness is signed in with, and switch between saved sign-ins. Saved sign-ins are kept in your desktop keyring.

Everything is also available from the `rigrune` command line.

## Harnesses

Antigravity, Claude Code, Codex, Cursor, Gemini CLI, GitHub Copilot, Grok, Kilo Code, Kiro and OpenCode.

Harnesses change their file layouts and log formats without notice. If one stops working after an update, [report it](https://github.com/pitchaya-s/rigrune/issues/new?template=harness.yml).

## Install

[Download a Linux package](https://github.com/pitchaya-s/rigrune/releases/tag/v0.1.0-alpha.1) for x86-64 with glibc 2.39 or newer. Choose desktop with CLI or CLI only. Both are available as `.deb`, `.rpm` and `.tar.gz` files. See the [installation guide](https://pitchaya-s.github.io/rigrune/install/) for commands and checksums.

For Arch packages and Cargo launcher registration in source builds, see [Arch Linux and desktop setup](docs/install.md#arch-linux).

To build the [first alpha](https://crates.io/crates/rigrune/0.1.0-alpha.1) locally, use a current stable Rust toolchain and a C compiler.

**CLI only**, including for remote machines

```sh
cargo install --locked --version 0.1.0-alpha.1 rigrune
rigrune --version
```

The **desktop and CLI** build requires the [Tauri Linux prerequisites](https://v2.tauri.app/start/prerequisites/). The crate includes the built interface, so Node.js is optional.

```sh
cargo install --locked --version 0.1.0-alpha.1 --features desktop rigrune
rigrune
```

Sign in with the [GitHub CLI](https://cli.github.com/) (`gh auth login`) or set `GH_TOKEN` so Discover isn't limited to 60 GitHub requests an hour. RigRune uses the token you already have and never stores it. See [Connect GitHub](docs/install.md#connect-github-recommended).

## Documentation

Read the guides at [pitchaya-s.github.io/rigrune](https://pitchaya-s.github.io/rigrune/), starting with [your first deployment](docs/quickstart.md). The [command reference](docs/commands.md) lists every CLI command.

## Privacy

RigRune has no account and no telemetry. It goes online only when you search, install or check versions. [Network and privacy](docs/privacy.md) lists every host it contacts.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) for building, testing and refreshing screenshots. Report security issues privately as described in [SECURITY.md](SECURITY.md).

[MIT licence](LICENSE). Bundled model prices come from LiteLLM, see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
