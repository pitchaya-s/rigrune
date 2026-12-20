# Changelog

## Unreleased

## 0.1.0-alpha.2

The second Linux preview keeps each skill to the harnesses you deploy it to, shares local MCP servers between deployments and makes the desktop app more consistent.

### Deploy

- Deployments skip skills a harness already reads from a shared folder such as `.claude/skills`, so they load once. The grid marks these cells with an arrow and the providing harness's logo, using a half-filled socket when only a collection's skills are provided. Reviews warn when turning one off takes skills from other harnesses.
- Codex skills now go to `.codex/skills` and Antigravity project skills to `_agents/skills`, so they no longer load in every harness that reads `.agents/skills`. Update existing deployments to move them.
- **Settings → Deployment → Skill sharing** stops GitHub Copilot, Grok, OpenCode and Kilo Code loading skills deployed to Claude Code. Each change is reviewed and can be restored from History. `rigrune compat` does the same from the command line.

### MCP servers

- Share a local, stateless MCP tool server across managed deployments. Review sharing by project or across projects, monitor clients and memory, and restart processes from the desktop or CLI. Dedicated remains the default.
- Consolidate matching MCP configurations, review incompatible entries and restore dedicated commands. Test a local connection and inspect the available tools.
- Inspect MCP servers alongside the list. Open a file directly in the right sidebar and expand the editor to full screen in MCP servers or Library.
- MCP servers use the Library table layout. Sort by any column, resize the server and mode columns, and see process totals in the status bar.

### Library and desktop

- Rename a collection in place by clicking its toolbar name or double-clicking its sidebar name. Drag collections in the sidebar to change their parent.
- Choose collection icons from the resource icon library. Click the icon beside a collection name to change its symbol or color.
- Search, check the resource count and save a filter from the Library toolbar. Suggest collections for Inbox resources from the New collection dialog.
- Collection actions move into one menu in the header. Add machine now lives in Machines and the machine picker, and all page headers share one height.
- Filter the Library by several scopes and readers at once, and combine recommendation topics in Discover. Saved filters, collection compositions and `rigrune list --reader A,B --location X --location Y` match any of the chosen values.
- Reader and harness filters show the chosen harness logos instead of a count, and local folders use a plain folder icon.
- Usage picks dates from a calendar instead of the browser's date fields, and every preset stays editable. Deploy locations use the same toggle style as the type filter. Assigned and Similar names appear in the sidebar once they have resources.
- Resize or collapse workspace panels and switch views from compact tab bars. MCP refresh now sits beside search.

### Install and update

- Build desktop and CLI packages for Arch Linux. Register the desktop launcher on first launch from Cargo, or run `rigrune install-launcher` manually.
- Check for published updates with `rigrune self-update` and upgrade a Cargo installation with the reviewed version.

### Upgrading from 0.1.0-alpha.1

Codex and Antigravity project deployments made by the first alpha show **Update available** in Deploy & sync. Apply the update to move their skills out of `.agents/skills`. Install the same version on every machine you manage over SSH. From this release on, `rigrune self-update` checks for newer versions.

## 0.1.0-alpha.1

RigRune's first Linux preview includes a standalone CLI and an optional desktop app.

- Organize skills, MCP servers, subagents, commands and hooks into collections. Search online directories and inspect files before installing them.
- Review changes before deploying to coding agents on this computer or over SSH. RigRune translates supported resources between harness formats and reports what it cannot carry over.
- Compare usage across multiple harnesses and up to 366 days of local records. Edit either date, choose daily or weekly bars and break down totals by model, project, machine, session or day.
- Track estimated monthly costs, inspect account quotas and switch saved sign-ins using the desktop keyring.

### Trying the alpha

Start with the [first deployment guide](https://pitchaya-s.github.io/rigrune/quickstart/) to try a sample skill. Review the target paths before applying changes to your own configuration. Usage history depends on the logs each harness retains. Cost estimates may differ from provider bills.

For a remote machine, install the same CLI version on both ends. The automatic SSH installer builds from the repository's current default branch.
