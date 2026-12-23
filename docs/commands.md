# Command line

Both the standalone CLI and the installed desktop binary accept `rigrune [OPTIONS] COMMAND`. Use the help for your installed build to check arguments.

```bash
rigrune --version
rigrune --help
rigrune account login --help
rigrune switch --help
```

| Global flag | Purpose |
| --- | --- |
| `--json` | Emit compact JSON for scripts. |
| `--ssh NAME` | Run a supported command on an added machine or a trusted SSH alias. |
| `--identity ID` | Supply the expected remote installation ID when it is not already registered. |

Uppercase names in the guides are placeholders. Quote paths and collection names containing spaces. Use `rigrune harnesses` for the available tool aliases.

## Find the right command

| Task | Commands |
| --- | --- |
| [Search and install](discover.md) | `search`, `recommend`, `browse`, `install`, `install-mcp`, `imports` |
| [Create a skill, agent or command](library.md#create-a-skill-agent-or-command) | `create` |
| [Find and group resources](library.md) | `list`, `filter`, `label`, `organize`, `collections`, `collection` |
| Manage scan paths and catalog | `path`, `root`, `catalog`, `save`, `scan` |
| [Read and change a document](library.md#inspect-and-edit) | `inspect`, `configure`, `edit`, `external` |
| [Deploy collections](deploy.md) | `deployment`, `assignments`, `switch`, `batch`, `expire`, `compat` |
| [Share MCP servers](shared-mcp.md) | `mcp add`, `mcp list`, `mcp mode`, `mcp consolidate`, `mcp doctor`, `mcp status`, `mcp restart` |
| [Manage a local install](install.md#desktop-launchers-and-upgrades) | `install-launcher` (desktop), `self-update` |
| Check or reverse a change | `history`, `outcome`, `restore` |
| Transfer individual resources | `export`, `import`, `update` |
| [Add machines, compare and transfer collections](machines.md) | `machines`, `machine`, `pair`, `digests`, `compare`, `pack`, `merge` |
| [Report identities and usage](usage.md) | `accounts`, `usage`, `context`, `budget` |
| [Manage sign-ins](accounts.md) | `account` |
| [Check harness versions](versions.md) | `versions`, `upgrade` |
| [Set device preferences](settings.md) | `settings`, `harnesses`, `harness` |
| Send a JSON request on standard input | `request` |
| [Run a hook written for another harness](deploy.md#share-hooks-between-harnesses) | `hook run` |

## Two ways to switch

`account switch` changes the default identity for one harness. `switch` previews or applies a collection's deployment.

```bash
rigrune account switch codex "name@example.org"
rigrune switch Frontend --harness codex
```

![Output of rigrune switch --help showing the required harness and collection and optional flags](assets/commands-light.png#only-light){ .preview loading=lazy }
![Output of rigrune switch --help showing the required harness and collection and optional flags](assets/commands-dark.png#only-dark){ .preview loading=lazy }

Read `<GROUP>` as the collection name. A value in angle brackets is a placeholder, and square brackets mark optional arguments. Omitting `--project` selects Home.

## Script a reviewed operation

Commands such as `switch`, `batch`, `edit` and `merge` return a review token before applying changes. Most catalog commands, including creating a collection, take effect immediately.

1. Run the operation without `--apply`. Inspect the target, changes and blockers.
2. Repeat with the same arguments, machine and input, adding `--apply REVIEW_TOKEN`.
3. If the input or current state changed, generate a fresh review. For a lost response, check the outcome first.

See the [worked example](quickstart.md#3-preview-the-change) for a reversible deployment.

## Automate a browser login

A detached flow returns a session ID. Keep the same machine and harness throughout. Poll for the browser prompt and again after approval. Only submit a code when the provider asks for one.

```bash
rigrune account login claude --detach
rigrune account poll claude SESSION_ID
```

Use `rigrune account submit claude SESSION_ID` with the code on standard input. To stop a pending login, run `rigrune account cancel claude SESSION_ID`. Avoid recording login responses in logs.
