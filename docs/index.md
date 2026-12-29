---
hide:
  - toc
---

# RigRune

Keep skills and MCP servers in one library, choose which coding agents can use them, and review every deployment before it changes files. Track usage and switch accounts on this computer or an SSH machine.
{: .intro }

[Install RigRune](install.md){ .md-button .md-button--primary }
[Try a first deployment](quickstart.md){ .md-button }

<div class="grid cards" markdown>

-   :material-compass-outline: **Find a skill**

    Search directories, inspect one skill in a repository and choose its collection.

    [Explore Discover →](discover.md)

-   :material-rocket-launch-outline: **Deploy a collection**

    Pick harnesses and projects, compare links and copies, and undo what you don't want.

    [Plan a deployment →](deploy.md)

-   :material-folder-sync-outline: **Set up another computer**

    Keep your collections in a private Git repository and get them on every laptop.

    [Sync through Git →](sync.md)

-   :material-folder-cog-outline: **Set up a project**

    Get what similar public projects use, or install what the project's own file asks for.

    [Set up a project →](projects.md)

-   :material-server-network-outline: **Share MCP servers**

    Run a local server once for all your agents, and test its connection.

    [Set up sharing →](shared-mcp.md)

-   :material-robot-outline: **Hand work to another agent**

    Start a harness with a collection for one run, or let one agent call another.

    [Start a run →](run.md)

-   :material-tune-variant: **One config for every harness**

    Choose effort, approvals, telemetry and 20 more settings once for all of them.

    [Set up the config →](config.md)

-   :material-shield-lock-outline: **Block risky commands**

    Stop every agent from running `git push --force`, or have them ask first.

    [Add a rule →](permissions.md)

-   :material-forum-outline: **Find an earlier session**

    Search what was said in any harness, read it, and continue where it stopped.

    [Search sessions →](sessions.md)

-   :material-notebook-edit-outline: **Correct what Claude Code remembers**

    Search its notes from every project, fix them, and give the good ones to every agent.

    [Open Memory →](memory.md)

-   :material-clipboard-check-outline: **Test a skill**

    Write a few prompts and see which harnesses open the skill for them.

    [Run a test →](skill-test.md)

-   :material-account-switch-outline: **Change accounts**

    See which harness uses an identity and switch its default sign-in.

    [Manage accounts →](accounts.md)

-   :material-chart-line: **Understand usage**

    Break down tokens by project or model and set a monthly spending alert.

    [Read usage reports →](usage.md)

</div>

## Inside the library

![All resources with seven example skills, harness icons and collection labels](assets/index-light.png#only-light){ .preview loading=lazy }
![All resources with seven example skills, harness icons and collection labels](assets/index-dark.png#only-dark){ .preview loading=lazy }

The strip on the left has the areas of the app: **Library**, **Discover**, **Deploy**, **Sessions** and **Usage**. The sidebar beside it has the pages of the area you are in. Select a row to inspect its files, or open a collection in the sidebar to narrow the list.

A **harness** is a coding tool such as Codex or Claude Code. A **reader** is a harness that can see a resource at its current location, and the **Harnesses** column shows the readers of each one. Several harnesses may share a directory. Check the readers in your deployment preview before applying it.

Prefer the terminal? Start with the [command reference](commands.md).
