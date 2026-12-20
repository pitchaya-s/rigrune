# Share an MCP server

Two agents can use one running copy of a local MCP server. For example, Codex and Gemini CLI can look up documentation through the same process. Each agent still sees its own requests, results and progress updates.

This feature is available in source builds after 0.1.0-alpha.1. Install the same build on each machine you manage.

## Choose a mode

| Mode | Where the server runs | When to use it |
| --- | --- | --- |
| Dedicated (default) | Each harness launches its own server | Browser sessions, stateful tools, custom permissions or credentials |
| Shared per project | The nearest registered project containing the agent's working directory, falling back to that directory | Stateless tools that need a project folder |
| Shared globally | Your home directory | Stateless tools that work across projects |

Sharing is local to one Linux account and one machine. It applies to one library entry or a group you explicitly consolidate. Matching names alone never enable sharing. Different effective environments, including different search paths, also get separate processes.

!!! warning "Share only trusted, stateless tools"
    Agents share any state the server keeps, including files and account access. A project folder determines which process handles a call. It does not limit filesystem access. Keep servers that rely on separate sessions or permissions dedicated.

## Inspect a server

Select a server name to see its sharing settings, matches and diagnostics in the right sidebar. Click the file path under the name to open the configuration directly, or choose **File** in the sidebar.

![The server list beside the docs-lookup configuration editor](assets/shared-mcp-file-light.png#only-light){ .preview loading=lazy }
![The server list beside the docs-lookup configuration editor](assets/shared-mcp-file-dark.png#only-dark){ .preview loading=lazy }

Choose **Full screen** to expand the editor. Press **Esc** to return to the sidebar. A file can define several servers, so check the server name before editing. RigRune keeps private account files such as `.claude.json` closed.

## Enable sharing

1. Pick **one** local stdio definition in the Library and inspect its command and arguments. Add it to a collection. For a clean starting point, use a library folder containing a `.mcp.json` file.
2. Open **MCP servers** on the destination machine. Select the server and choose a mode. The idle timeout defaults to 300 seconds and accepts 1 to 86,400 seconds.

    ![The docs-lookup server with Shared globally selected, a 300-second idle timeout and deployments to Codex and Gemini CLI](assets/shared-mcp-mode-light.png#only-light){ .preview loading=lazy }
    ![The docs-lookup server with Shared globally selected, a 300-second idle timeout and deployments to Codex and Gemini CLI](assets/shared-mcp-mode-dark.png#only-dark){ .preview loading=lazy }

3. Choose **Review changes**. Check the source and managed destination paths, then **Apply changes**. RigRune updates existing deployments together and remembers the mode for future ones.
4. In [Deploy & sync](deploy.md), deploy that collection to the harnesses that should share the server. Review each change. An unmanaged source entry still launches its own copy. To include it, opt in to managing the existing entry during deployment where that harness supports it.
5. Reconnect the agents. The first connection starts the worker and server.

## Consolidate matching entries

If you already configured the same server in several harnesses, open **MCP servers** and choose **With matches**. The count is the number of rows with compatible entries. Select the match count under a server's mode to compare the names, readers and paths.

![A matching Cursor entry selected for consolidation with docs-lookup](assets/shared-mcp-matches-light.png#only-light){ .preview loading=lazy }
![A matching Cursor entry selected for consolidation with docs-lookup](assets/shared-mcp-matches-dark.png#only-dark){ .preview loading=lazy }

1. Check the command and arguments in the listed files. Tick only the entries that should share state. RigRune compares the executable name and ordered arguments across configuration formats. **Kept separate** explains conflicts such as a different argument or an environment override.
2. Choose **Review consolidation**. Check each file RigRune will update. A new group defaults to **Shared per project** with a 300-second timeout. Adding entries to an existing group keeps that group's mode and timeout.
3. Choose **Apply changes** and reconnect the agents. Each harness keeps its original name. You can search for any of those names in **MCP servers**. Open **Sharing** to change the timeout or choose **Dedicated** to separate the entire group.

RigRune can update an existing native entry directly. Library folders, `.claude.json` and `.vscode/mcp.json` remain untouched and can participate through their managed deployments. For two sources that are already shared separately, switch one to **Dedicated** before adding it to the other. RigRune checks the files again when you apply a review.

## Check the connection

Open **MCP servers**. In this example, `docs-lookup` is **Running** with **2** clients, which confirms that Codex and Gemini CLI are using the same process. The status bar below the list totals shared processes, clients and memory. Select a column heading to sort, or select the row to see the connected agents, process ID and uptime.

![MCP servers showing docs-lookup running with two clients, Playwright dedicated and repo-search idle](assets/shared-mcp-light.png#only-light){ .preview loading=lazy }
![MCP servers showing docs-lookup running with two clients, Playwright dedicated and repo-search idle](assets/shared-mcp-dark.png#only-dark){ .preview loading=lazy }

Closing the desktop app leaves the server running. The worker shuts down after the last client disconnects and the idle timeout passes.

Select **Dedicated** and review again to turn off sharing. This restores the approved command to managed deployments. [History](deploy.md#recover-after-an-interruption) can also undo the latest change. Existing sessions keep using their current process until disconnected.

## Test a server and inspect its tools

Open **Diagnostics** on a server to check its executable and see why agents might be running separate processes. Opening this view never starts the command. For a project-specific test, choose a registered project as the working directory. A global server always runs from home.

Review the source file before choosing **Test connection**. The test runs a temporary copy with your account's access and the shared worker's environment. A launcher such as `npx` may download software. RigRune initializes the session, lists the tools and stops the temporary process. It never invokes a tool or disconnects live clients.

![A successful connection test showing the MCP version, elapsed time and three tool names](assets/shared-mcp-diagnostics-light.png#only-light){ .preview loading=lazy }
![A successful connection test showing the MCP version, elapsed time and three tool names](assets/shared-mcp-diagnostics-dark.png#only-dark){ .preview loading=lazy }

A successful test confirms that the command can start and advertise tools. Check the live client count separately to verify that agents have reconnected. If the test times out after ten seconds, check whether startup requires a download or interactive sign-in. For SSH machines, run the active test locally on the destination.

## Limits and troubleshooting

- The shared connection supports synchronous tool discovery and calls, progress, cancellation and tool list changes. Use Dedicated for resources, prompts, sampling, elicitation, tasks or client-provided roots. RigRune cannot determine whether a tool keeps private state from its definition.
- Sharing accepts portable local commands with plain arguments. HTTP, custom environment settings, conditional activation, credentials and permission overrides are excluded. Review arguments for secrets yourself. RigRune keeps the approved command and arguments in local library state.
- A shared worker inherits only `HOME`, absolute `PATH` entries, `LANG`, `LC_ALL`, `XDG_DATA_HOME`, `XDG_CONFIG_HOME`, `XDG_CACHE_HOME`, `SSL_CERT_FILE` and `SSL_CERT_DIR` if set. Keep the same RigRune data directory available to each agent. Tools needing additional variables should use Dedicated.
- **Per harness** means each harness starts and stops its own process, so RigRune doesn't track it. Memory reports the resident size of the shared server process alone. For a launcher such as `npx`, child processes may use additional memory.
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

# Choose a second ID from the first entry's matches
rigrune mcp consolidate "RESOURCE_ID" "MATCH_ID"
rigrune mcp consolidate "RESOURCE_ID" "MATCH_ID" --apply REVIEW_TOKEN

# Check first, then start a temporary process with the returned token
rigrune mcp doctor "RESOURCE_ID"
rigrune mcp doctor "RESOURCE_ID" --test REVIEW_TOKEN
```

For a working directory other than home, pass `--project /absolute/registered/path` to both doctor commands.

The other mode names are `global` and `dedicated`. To restart a worker, use `rigrune mcp restart INSTANCE_ID` with its `instance` value from status. The generated harness configuration invokes `rigrune mcp connect` automatically.
