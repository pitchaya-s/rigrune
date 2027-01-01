# Network and privacy

RigRune has no account, no telemetry and no crash reporting. It reads and writes files on your machines and runs your harnesses' own commands. It contacts the network only when you use one of the features below.

## Hosts RigRune contacts

| When | Host | What is sent |
| --- | --- | --- |
| Searching in **Discover** | `skills.sh`, `skillsmp.com`, `www.agentskills.in`, `claudeskills.info` | Your search text |
| Searching MCP servers, or [setting up a project](projects.md) whose file names a listed one | `registry.modelcontextprotocol.io`, `api.mcp.github.com` | Your search text, or the server's name |
| Searching the lists that RigRune downloads whole | `raw.githubusercontent.com` for Claude Code plugins, `awesome-copilot.github.com`, `www.aitmpl.com`, `desktop.docker.com` | A request for the list. RigRune searches it on your machine, so your search text stays there. |
| Opening or installing a skill from GitHub, or setting up a project that uses one | `api.github.com`, `codeload.github.com`, `raw.githubusercontent.com` | The repository, path and revision. A GitHub token if one is available, see below. |
| Looking at [suggestions for a project](projects.md#where-the-percentages-come-from), at most once a week | `raw.githubusercontent.com` | A request for the table of what public projects use. It's the same file for everyone. |
| [Deploying an MCP server](deploy.md#test-before-deploying) that has an address | The host of that address | A request to start a session, without the keys in its settings. RigRune only checks that the server answers. |
| Syncing with a [Git repository](sync.md) you connected | The host of that repository, such as `github.com` | The collections you chose, after you review them, and Claude Code's [notes](memory.md#sync-notes-between-computers) only if you turned that on. Git signs in the way it does in a terminal, and puts your Git name and email in the commit. When a skill from GitHub seems to have a secret in it, RigRune asks GitHub without signing in whether everyone can read it there. |
| Choosing **Check for updates** in **Settings → About**, or running `rigrune self-update` | `index.crates.io` | A request for the RigRune version index. Applying an upgrade from the command line also runs Cargo to download and build the selected release. |
| Checking harness versions | `registry.npmjs.org` | The npm package name of each harness |
| Checking the Antigravity version | Google's Antigravity update manifest on `run.app` | Your CPU architecture |

Opening **Discover** also asks these sources about up to two broad topics from what you use, such as `frontend` or `testing`, to recommend something. The names of your resources stay on your machine.

[Suggestions for a project](projects.md#how-rigrune-picks), also the ones in **Discover**, come from a table of [what public projects use](projects.md#where-the-percentages-come-from). RigRune reads the project on your machine and sends nothing about it. It downloads a newer table once a week, unless you turn off **Update suggestions** in **Settings → Privacy**. When you [ask a harness for more](projects.md#ask-a-harness-for-more), its provider gets what you ask for, the start of the README, the package names, the names in the project's top folder, and names and descriptions from your library. With **Let it read the project**, which is off until you choose it, the provider also gets the files that the model opens in [a copy without keys and ignored files](projects.md#let-it-read-the-project). When you open or install a suggested skill, it asks GitHub for that one, like any other.

Others run these directories, not RigRune. Their results reflect their own ranking and moderation. Turn any of them off in **Settings → Workspace → Discover search sources**.

Requests use `curl` with your system's proxy and certificate settings.

## GitHub token

Unauthenticated GitHub API calls are limited to 60 an hour, which browsing a few large repositories can use up. RigRune looks for a token in this order:

1. The `GH_TOKEN` environment variable
2. The `GITHUB_TOKEN` environment variable
3. `gh auth token` from the GitHub CLI, if you are signed in

The token is sent only to `api.github.com`, passed to `curl` on standard input so it never appears in a process list, and never stored by RigRune. A token with no scopes is enough for public repositories.

## Sign-in and usage

Sign-in runs the harness's own login command. Approval pages open in your browser, and RigRune checks each link against the provider hosts it expects before opening it. RigRune never sees your password.

Usage and account limits come from files and commands of the harnesses on your machine. RigRune does not send them anywhere. **Last used** and **Context** read the same session logs for the names of skills, agents, commands and MCP servers, and keep nothing. **Permissions** reads them for how each shell command starts, and keeps nothing either. **Accounts** keeps [a history of your limits](accounts.md#where-the-history-comes-from) on the same computer, with the account name, percentages and times. [Using a saved reset](accounts.md#use-a-saved-reset) goes through Codex, which tells OpenAI. **Sessions** keeps [a copy of the messages](sessions.md#what-rigrune-keeps) on the same computer, without secrets, until you turn it off. For saved sign-ins and where they are kept, see [Accounts and sign-in](accounts.md#where-saved-sign-ins-are-kept).

## Secrets

RigRune takes passwords, keys and tokens out of three things, and writes `[hidden]` in their place.

- **What an MCP server writes when its test fails.** RigRune knows the values in the server's own settings and hides those first. It also hides the token formats of common services, values after names such as `password` and `API_KEY`, private keys, sign-in details in addresses, and long random strings.
- **What you share**, from **Share** or from `rigrune pack` and `rigrune export`. Only what is very likely a secret is taken out here, so an example such as `sk-xxxxxxxx` stays. RigRune lists the files and lines, and the dialog lets you put them back.
- **The copy of your messages** that [Sessions](sessions.md#what-rigrune-keeps) searches, whatever **Hide secrets** says. The harnesses' own logs still have them.

When you [sync through Git](sync.md#what-stays-on-each-computer), a resource that seems to have a secret in it stays on this computer as a whole, unless it is unchanged from a public repository on GitHub.

No filter finds every secret. Read a collection through before you send it, and an error message before you paste it somewhere public.

To see and share everything as it is, turn off **Hide secrets** in **Settings → Privacy**, or run:

```bash
rigrune settings set secrets:hide off
```

The filter runs on your computer and sends nothing anywhere. It doesn't change your files, or what the editor shows. RigRune doesn't open files with account details, such as `~/.claude.json`, unless you turn on **Show private files** in the same panel.

## Remote machines

Commands for another machine run through your own `ssh` client. A machine added by address signs in with your SSH keys and configuration. A paired machine signs in with a key RigRune created for it, which that machine only lets run RigRune. RigRune starts `rigrune serve-stdio` on the remote machine and exchanges requests over that connection. Nothing goes through a RigRune server.

To answer faster, RigRune keeps the SSH connection open for 10 minutes after the last request, through a socket in `~/.local/share/rigrune/links` that only you can use. While the app is open, RigRune also stays running on the other machine for that time, so that it doesn't have to read the library again for each change. This computer keeps the last list of the other machine's library in `~/.local/share/rigrune/libraries`, and that machine keeps the last three it sent in `~/.local/share/rigrune/replies`, so that only changes go over the connection. These files have names, paths and descriptions of resources, not their contents, and only you can read them. Removing the machine closes the connections and deletes its list.

## Shared MCP servers

When you enable [MCP sharing](shared-mcp.md), agents communicate with a local worker through a private Unix socket. RigRune stores the approved command and arguments in library state. The worker records its latest startup or connection failure locally without saving tool messages or server stderr. Server processes can access files and contact external services under your account. Check the server's behavior and permissions before sharing it.

Opening **Diagnostics** checks local configuration and the executable path. **Test connection** runs the configured command on this machine. The temporary process has the same file and network access as a shared server. RigRune requests tool names without invoking tools. When the test fails, it shows the last lines the server wrote, [without secrets](#secrets). Neither those lines nor the results go into library history. [Deploying a server](deploy.md#test-before-deploying) runs the same test on the machine it goes to, after you apply the review.
