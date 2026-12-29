# Command line

Both the standalone CLI and the installed desktop binary accept `rigrune [OPTIONS] COMMAND`. Use the help for your installed build to check arguments.

```bash
rigrune --version
rigrune --help
rigrune account login --help
rigrune deploy --help
```

| Global flag | Purpose |
| --- | --- |
| `--json` | Print compact JSON for scripts. |
| `--ssh NAME` | Run a supported command on an added machine or a trusted SSH alias. |
| `--identity ID` | Supply the expected remote installation ID when it is not already registered. |

Uppercase names in the guides are placeholders. Quote paths and collection names containing spaces. Use `rigrune harnesses` for the available tool aliases.

## Complete names with Tab

`rigrune completions` prints a script for your shell. Add its line to the shell's startup file:

```bash
# bash, in ~/.bashrc
source <(rigrune completions bash)

# zsh, in ~/.zshrc after compinit
source <(rigrune completions zsh)

# fish, in ~/.config/fish/completions/rigrune.fish
rigrune completions fish | source
```

Tab then completes commands, options and the names on this machine: collections, resources, projects, harnesses and added machines. Shells ask RigRune each time, so new names appear at once.

## Find the right command

| Task | Commands |
| --- | --- |
| [Search and install](discover.md) | `search`, `recommend`, `browse`, `install`, `install-mcp`, `imports` |
| [Create a skill, agent or command](library.md#create-a-skill-agent-or-command) | `create` |
| [Copy something from a harness to the library](library.md#copy-something-from-a-harness-to-the-library) | `copy` |
| [Find and group resources](library.md) | `list`, `filter`, `label`, `organize`, `collections`, `collection` |
| Manage scan paths and catalog | `path`, `root`, `catalog`, `save`, `scan` |
| [Read and change a document](library.md#inspect-and-edit) | `inspect`, `configure`, `edit`, `external` |
| [See which harnesses open a skill](skill-test.md) | `test` |
| [Deploy collections](deploy.md) | `deploy`, `deployments`, `deployment`, `batch`, `expire`, `compat` |
| [Get suggestions for a project](projects.md#get-suggestions-from-your-library) | `project suggest` |
| [Set up a project from its file, or write one](projects.md#install-what-a-project-asks-for) | `project install`, `project save` |
| [Switch between sets of deployments](deploy.md#switch-between-profiles) | `profile`, `profile save`, `profile rename`, `profile delete` |
| [Start a harness with a collection](run.md) | `run` |
| [Let agents use RigRune](run.md#let-agents-use-rigrune) | `teach` |
| [Set up every harness the same way](config.md) | `config`, `config list`, `config show`, `config set`, `config unset`, `config copy`, `config apply`, `config edit` |
| [Block commands, or have harnesses ask first](permissions.md) | `permissions`, `permissions block`, `permissions ask`, `permissions copy`, `permissions remove`, `permissions ran` |
| [Search and resume sessions](sessions.md) | `sessions`, `sessions show`, `sessions resume` |
| [Read and change Claude Code's notes](memory.md) | `memory`, `memory show`, `memory edit`, `memory index`, `memory delete`, `memory use` |
| [Share MCP servers](shared-mcp.md) | `mcp add`, `mcp list`, `mcp mode`, `mcp consolidate`, `mcp doctor`, `mcp status`, `mcp restart` |
| [Manage a local install](install.md#desktop-launchers-and-upgrades) | `install-launcher` (desktop), `completions`, `self-update` |
| Check or reverse a change | `history`, `undo`, `outcome` |
| Transfer individual resources | `export`, `import`, `update` |
| [Add machines, compare and transfer collections](machines.md) | `machines`, `machine`, `pair`, `digests`, `compare`, `pack`, `merge` |
| [Keep computers the same through Git](sync.md) | `sync`, `sync connect`, `sync list`, `sync disconnect` |
| [Keep skills only where you use them](usage.md#keep-skills-only-where-you-use-them) | `cleanup` |
| [Report identities and usage](usage.md) | `accounts`, `usage`, `context`, `budget` |
| [Manage sign-ins](accounts.md) | `account` |
| [Check harness versions](versions.md) | `versions`, `upgrade` |
| [Set device preferences](settings.md) | `settings`, `harnesses`, `harness` |
| Send a JSON request on standard input | `request` |
| [Run a hook written for another harness](deploy.md#share-hooks-between-harnesses) | `hook run` |

## Name things the short way

Use a resource's name, such as `review`. If several share it, the command lists their paths and you pass one, such as `~/.codex/skills/review`. Harnesses go by the short names in `rigrune harnesses`, and upper or lower case doesn't matter in collection names.

```bash
rigrune collection create Frontend
rigrune collection add Frontend review reviewer
rigrune deploy Frontend codex claude
rigrune deployments
```

![A terminal where rigrune deploy lists its changes for two harnesses and asks before applying them](assets/commands-light.png#only-light){ .preview loading=lazy }
![A terminal where rigrune deploy lists its changes for two harnesses and asks before applying them](assets/commands-dark.png#only-dark){ .preview loading=lazy }

Commands that write files, such as `deploy`, `merge`, `mcp mode` and `compat`, show a review and ask first. `rigrune undo` takes back the latest change. Changes to the library, such as creating a collection, take effect at once.

## Use it in a script

Add `--yes` to apply without a question. If something needs a decision, the command stops and says what to add.

```bash
rigrune deploy Frontend codex claude --replace all --yes
```

`deploy` [tests new MCP servers](deploy.md#test-before-deploying) first. With `--yes`, it warns about the ones that don't work and deploys them. Add `--no-test` to leave the test out.

Commands print JSON when their output goes to a pipe or a file, or with `--json`. `list`, `usage`, `accounts`, `context` and `versions` print tables there too, unless you add `--json`.

To look at a plan before a later step applies it, use its review token.

1. Run the command with `--json`. Check `changes` and `blocked`.
2. Repeat it with the same arguments, machine and input, adding `--apply REVIEW_TOKEN`.
3. If the input or the machine changed in between, get a new review. For a lost response, run `rigrune outcome REVIEW_TOKEN` first.

See the [worked example](quickstart.md#3-preview-the-change) for a reversible deployment.

## Automate a browser login

A detached flow returns a session ID. Keep the same machine and harness throughout. Poll for the browser prompt and again after approval. Only submit a code when the provider asks for one.

```bash
rigrune account login claude --detach
rigrune account poll claude SESSION_ID
```

Use `rigrune account submit claude SESSION_ID` with the code on standard input. To stop a pending login, run `rigrune account cancel claude SESSION_ID`. Avoid recording login responses in logs.
