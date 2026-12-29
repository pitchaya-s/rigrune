# Share an MCP server

Two agents can use one running copy of a local MCP server. For example, Codex and Gemini CLI can look up documentation through the same process. Each agent still sees its own requests, results and progress updates.

This feature is available from 0.1.0-alpha.2. Install the same version on each machine you manage.

## Choose a mode

| Mode | Where the server runs | When to use it |
| --- | --- | --- |
| Dedicated (default) | Each harness launches its own server | Browser sessions, stateful tools, custom permissions or credentials |
| Shared per project | The nearest registered project containing the agent's working directory, falling back to that directory | Stateless tools that need a project folder |
| Shared globally | Your home directory | Stateless tools that work across projects |

Sharing is local to one Linux account and one machine. It applies to the server you share and the entries you leave ticked with it. Matching names alone never enable sharing. Agents with a different environment, such as another `LANG`, get separate processes. So do agents whose `PATH` finds another copy of the server's program.

!!! warning "Share only trusted, stateless tools"
    Agents share any state the server keeps, including files and account access. A project folder determines which process handles a call. It does not limit filesystem access. Keep servers that rely on separate sessions or permissions dedicated.

## Inspect a server

Select a server name to see its sharing settings, matches and diagnostics in the details pane. Choose its icon to change how it looks here and in the library. Choose **Edit config** to open the shared configuration or the dedicated server’s entry. For dedicated servers you can also click the file path in the server list. For local dedicated servers, the adjacent **Open in external editor** button opens the file in your configured editor.

![The server list beside the docs-lookup shared configuration editor](assets/shared-mcp-file-light.png#only-light){ .preview loading=lazy }
![The server list beside the docs-lookup shared configuration editor](assets/shared-mcp-file-dark.png#only-dark){ .preview loading=lazy }

Choose **Full screen** to expand the editor. Press **Esc** to return to the details pane. For dedicated servers, **Edit config** opens on **This entry**, which shows only the selected server's entry. Saving changes only that entry and keeps the rest of the file, comments included. Choose **Whole file** to see everything else in the file.

Entries in private account files such as `.claude.json` can be viewed and edited this way, because the rest of the file stays hidden. The whole file stays closed unless you turn on **Settings → Privacy → Show private files**. Even then it opens read-only.

## Enable sharing

1. Open **Library → MCP servers** on the machine where the agents run. The list has the servers in your harnesses' own settings and in your library. Select one and check its command. To start with a new server, [add it from its setup page](library.md#add-an-mcp-server). A server you add with variables is already shared per project.
2. Under **Sharing**, choose **Per project** or **Global**. The idle timeout defaults to 300 seconds and accepts 1 to 86,400 seconds.

    ![The docs-lookup server with Shared globally selected, a 300-second idle timeout, deployments to Codex and Gemini CLI and a ticked Cursor entry](assets/shared-mcp-mode-light.png#only-light){ .preview loading=lazy }
    ![The docs-lookup server with Shared globally selected, a 300-second idle timeout, deployments to Codex and Gemini CLI and a ticked Cursor entry](assets/shared-mcp-mode-dark.png#only-dark){ .preview loading=lazy }

3. RigRune ticks every other entry that starts the same server. Clear the ones that should keep a copy of their own.
4. Choose **Review changes**, check each file RigRune will update, then **Apply changes**. The entries now connect to one shared server. You don't need to deploy anything.
5. Reconnect the agents. The first connection starts the worker and server.

To give the server to a harness that doesn't have it yet, [deploy](deploy.md) its collection there. Deployments of a shared server connect to it too. Where a harness already has the same server in its own settings, the deployment leaves a connected entry alone and replaces one that still starts its own copy.

RigRune changes the entry in the harness's settings file and keeps the rest of the file. A file in a project, such as `.mcp.json`, may belong to a Git repository. The connection only works on your computer, so clear that entry or don't commit the change.

Up to version 0.1.0-beta.6, sharing changed deployments only, and an entry in a harness's own settings kept starting its own copy. Such an entry now says **Still starts its own copy**. Choose **Review changes** to connect it.

## Choose which entries share

If you already configured the same server in several harnesses, choose **with matches** to see only those rows. Select the match count under a server's mode to compare the names, harnesses and paths.

RigRune compares the program and its arguments in order, across configuration formats. Different environment variables or working folders don't keep entries apart. An entry with the same name and another command is listed with the reason it stays separate.

A match that says **Already shared** has a shared server of its own. Tick it to turn the two into one. Everything connected to it comes along.

Each harness keeps its original name for the server and its own settings, such as a timeout or the enabled switch. You can search for any of those names in **MCP servers**. A shared server doesn't take in new matches by itself. Select it and tick them.

An entry that says **Turned off in this file** came from a deployment that you removed. RigRune took it out of that harness's settings and kept a backup. To connect it again, deploy its collection to that harness.

To unlink one entry, clear its checkbox, choose **Review changes**, then **Apply changes**. RigRune restores the original command in that harness file. Managed copies of the unlinked entry use the last shared config independently. The remaining entries keep sharing, and the shared config retains any environment variables previously merged from the unlinked entry. Choose **Dedicated** to separate the entire group.

RigRune never changes the library's own copy of a server. It checks the files again when you apply a review.

## Edit the shared config

A shared server starts from one config: its `command`, `args`, `env` and `cwd`. RigRune builds it from the server you share. When other entries join, the selected server's values win. Variables that only another entry sets are added. The review lists each difference by variable name and never shows values.

Choose **Edit config** on a shared server to read or edit it. Saving goes through a review and updates the connection in each harness entry, so running workers retire and the next connection starts the new config. A relative `cwd` starts from the folder the server would run in.

```json
{
  "command": "/home/me/.local/bin/docs",
  "args": ["mcp"],
  "env": { "DOCS_TOKEN": "…" }
}
```

RigRune keeps each config in a private file under its data folder, such as `~/.local/share/rigrune/mcp/servers/`, readable only by you. Library state and History keep only a digest of it, so values such as API keys stay out of them. Shared servers don't expand `${VAR}` references. Put the value in the config instead.

Edit it here rather than in another program. A shared server doesn't start from a file that changed outside RigRune.

Settings that only a harness reads stay on that harness's entry, next to the `rigrune mcp connect` command.

In the library, a shared server is one resource, however many harnesses have an entry for it. It shows **Shared config** instead of a file, with the readers and collections of all its entries, and **Edit config** opens the shared config. That stays the same when you remove it from the harness you shared it from.

## Check the connection

Open **Library → MCP servers**. In this example, `docs-lookup` is **Running** with **2** clients, which confirms that Codex and Gemini CLI are using the same process. The status bar below the list totals shared processes, clients and memory. Select a column heading to sort, or select the row to see the connected agents, process ID and uptime.

![MCP servers showing docs-lookup running with two clients, Playwright dedicated and repo-search idle](assets/shared-mcp-light.png#only-light){ .preview loading=lazy }
![MCP servers showing docs-lookup running with two clients, Playwright dedicated and repo-search idle](assets/shared-mcp-dark.png#only-dark){ .preview loading=lazy }

Closing the desktop app leaves the server running. The worker shuts down after the last client disconnects and the idle timeout passes.

Select **Dedicated** and review again to turn off sharing. A server you added with variables stays shared, because a dedicated entry would copy their values into each harness's settings. Entries in harness files return to the text they had before sharing. Managed deployments get the shared config. [History](deploy.md#recover-after-an-interruption) can also undo the latest change. Existing sessions keep using their current process until disconnected.

## Test a server and inspect its tools

Select a server and look under **Diagnostics** to check its command and see why agents might be running separate processes. Opening this view never starts the command. A server from a project starts in that project, and you can choose another registered project as the working directory. A global server always runs from home.

Review the source file before choosing **Test connection**. The test runs a temporary copy with your account's access and the shared worker's environment. For a dedicated server, RigRune also fills in the [environment variables it refers to](deploy.md#servers-that-need-an-api-key), and tells you when one isn't set where RigRune started. A launcher such as `npx` may download software. RigRune initializes the session, lists the tools and stops the temporary process. It never invokes a tool or disconnects live clients. When the test fails, it shows the last lines the server wrote, with [passwords, keys and tokens hidden](privacy.md#secrets).

![A successful connection test showing the MCP version, elapsed time and three tool names](assets/shared-mcp-diagnostics-light.png#only-light){ .preview loading=lazy }
![A successful connection test showing the MCP version, elapsed time and three tool names](assets/shared-mcp-diagnostics-dark.png#only-dark){ .preview loading=lazy }

A successful test confirms that the command can start and advertise tools. Check the live client count separately to verify that agents have reconnected. If the test times out after 30 seconds, try once more in case a package was still downloading, then check whether the server needs you to sign in. For SSH machines, run the active test locally on the destination. RigRune also [tests a server when you deploy it](deploy.md#test-before-deploying), on other machines too.

## Limits and troubleshooting

- The shared connection supports synchronous tool discovery and calls, progress, cancellation and tool list changes. Use Dedicated for resources, prompts, sampling, elicitation, tasks or client-provided roots. RigRune cannot determine whether a tool keeps private state from its definition.
- Sharing accepts any local server that RigRune can start, including commands given as paths. Remote servers already run once for every client, so they stay dedicated.
- A shared worker inherits only `HOME`, absolute `PATH` entries, `LANG`, `LC_ALL`, `XDG_DATA_HOME`, `XDG_CONFIG_HOME`, `XDG_CACHE_HOME`, `SSL_CERT_FILE` and `SSL_CERT_DIR` if set, plus the variables in its config. Keep the same RigRune data directory available to each agent. Harness settings that pass variables through, such as Codex's `env_vars`, don't reach a shared server. Add those variables to the config.
- **Per harness** means each harness starts and stops its own process, so RigRune doesn't track it. Memory reports the resident size of the shared server process alone. For a launcher such as `npx`, child processes may use additional memory.
- RigRune writes the absolute path to its binary into managed configs. If you move it, review the mode again with the installed binary. If a source's command changes, the worker keeps the config's command until you review sharing again. That review takes the new command and keeps the config's environment and folder.
- Each connection accepts newline-delimited messages up to 4 MiB. A worker supports up to 64 clients and 256 outstanding requests. Initialization times out after 30 seconds.
- **Restart** disconnects all clients of that process. After a crash, reconnect to start a fresh server. Check whether an interrupted tool call completed before retrying. RigRune never replays it automatically.

## Command line

Each change shows its review and asks before it goes ahead. Name a server as `rigrune mcp list` shows it. When two servers have the same name, use the path with the name, such as `~/.codex/config.toml#docs`. A shared server also goes by the path of any of its entries.

```bash
rigrune mcp list
rigrune mcp mode docs project --idle 300
rigrune mcp status

# Leave out other entries that start the same server
rigrune mcp mode docs project --alone

# Add an entry to a shared server, or join two shared servers
rigrune mcp consolidate ~/.claude.json#docs ~/.codex/config.toml#docs

# Print a shared server's config, then review and apply an edited copy
rigrune mcp config docs
rigrune mcp config docs --expected REVISION < config.json

# See what a server starts, then start it once to list its tools
rigrune mcp doctor docs
```

A server from a project starts there. For another working directory, pass `--project` with the path or name of a registered project.

The other mode names are `global` and `dedicated`. To restart a worker, use `rigrune mcp restart INSTANCE_ID` with its `instance` value from status. The generated harness configuration invokes `rigrune mcp connect` automatically.
