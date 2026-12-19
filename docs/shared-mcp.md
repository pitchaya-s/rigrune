# Share an MCP server

Two agents can use one running copy of a local MCP server. For example, Codex and Gemini CLI can look up documentation through the same process. Each agent still sees its own requests, results and progress updates.

This feature is available in source builds after 0.1.0-alpha.1. Install the same build on each machine you manage.

## Choose a mode

| Mode | Where the server runs | When to use it |
| --- | --- | --- |
| Dedicated (default) | Each harness launches its own server | Browser sessions, stateful tools, custom permissions or credentials |
| Shared per project | The nearest registered project containing the agent's working directory, falling back to that directory | Stateless tools that need a project folder |
| Shared globally | Your home directory | Stateless tools that work across projects |

Sharing is local to one Linux account and one machine. It applies to deployments of **one library entry**. Two sources with identical names stay separate. Different effective environments, including different search paths, also get separate processes.

!!! warning "Share only trusted, stateless tools"
    Agents share any state the server keeps, including files and account access. A project folder determines which process handles a call. It does not limit filesystem access. Keep servers that rely on separate sessions or permissions dedicated.

## Enable sharing

1. Pick **one** local stdio definition in the Library and inspect its command and arguments. Add it to a collection. For a clean starting point, use a library folder containing a `.mcp.json` file.
2. Open **MCP servers** on the destination machine. Select the server and choose a mode. The idle timeout defaults to 300 seconds and accepts 1 to 86,400 seconds.

    ![The docs-lookup server with Shared globally selected, a 300-second idle timeout and deployments to Codex and Gemini CLI](assets/shared-mcp-mode-light.png#only-light){ .preview loading=lazy }
    ![The docs-lookup server with Shared globally selected, a 300-second idle timeout and deployments to Codex and Gemini CLI](assets/shared-mcp-mode-dark.png#only-dark){ .preview loading=lazy }

3. Choose **Review changes**. Check the source and managed destination paths, then **Apply changes**. RigRune updates existing deployments together and remembers the mode for future ones.
4. In [Deploy & sync](deploy.md), deploy that collection to the harnesses that should share the server. Review each change. An unmanaged source entry still launches its own copy. To include it, opt in to managing the existing entry during deployment where that harness supports it.
5. Reconnect the agents. The first connection starts the worker and server.

## Check the connection

Open **MCP servers**. In this example, **1 shared process · 2 clients** confirms that Codex and Gemini CLI are using the same `docs-lookup` server. Select the row to see the connected agents, process ID and uptime.

![MCP servers showing docs-lookup running with two clients, Playwright dedicated and repo-search idle](assets/shared-mcp-light.png#only-light){ .preview loading=lazy }
![MCP servers showing docs-lookup running with two clients, Playwright dedicated and repo-search idle](assets/shared-mcp-dark.png#only-dark){ .preview loading=lazy }

Closing the desktop app leaves the server running. The worker shuts down after the last client disconnects and the idle timeout passes.

Select **Dedicated** and review again to turn off sharing. This restores the approved command to managed deployments. [History](deploy.md#recover-after-an-interruption) can also undo the latest change. Existing sessions keep using their current process until disconnected.

## Limits and troubleshooting

- The shared connection supports synchronous tool discovery and calls, progress, cancellation and tool list changes. Use Dedicated for resources, prompts, sampling, elicitation, tasks or client-provided roots. RigRune cannot determine whether a tool keeps private state from its definition.
- Sharing accepts portable local commands with plain arguments. HTTP, custom environment settings, conditional activation, credentials and permission overrides are excluded. Review arguments for secrets yourself. RigRune keeps the approved command and arguments in local library state.
- A shared worker inherits only `HOME`, absolute `PATH` entries, `LANG`, `LC_ALL`, `XDG_DATA_HOME`, `XDG_CONFIG_HOME`, `XDG_CACHE_HOME`, `SSL_CERT_FILE` and `SSL_CERT_DIR` if set. Keep the same RigRune data directory available to each agent. Tools needing additional variables should use Dedicated.
- **Untracked** means the harness manages its own process. Memory reports the resident size of the shared server process alone. For a launcher such as `npx`, child processes may use additional memory.
- RigRune writes the absolute path to its binary into managed configs. If you move it, review the mode again with the installed binary. If a source command changes, review it again before new deployments. The worker uses the last approved command until then.
- Each connection accepts newline-delimited messages up to 4 MiB. A worker supports up to 64 clients and 256 outstanding requests. Initialization times out after 30 seconds.
- **Restart** disconnects all clients of that process. After a crash, reconnect to start a fresh server. Check whether an interrupted tool call completed before retrying. RigRune never replays it automatically.

## Command line

Find the resource ID with `rigrune mcp list`. Use the same arguments for preview and apply.

```bash
rigrune mcp list
rigrune mcp mode "RESOURCE_ID" project --idle 300
rigrune mcp mode "RESOURCE_ID" project --idle 300 --apply REVIEW_TOKEN
rigrune mcp status
```

The other mode names are `global` and `dedicated`. To restart a worker, use `rigrune mcp restart INSTANCE_ID` with its `instance` value from status. The generated harness configuration invokes `rigrune mcp connect` automatically.
