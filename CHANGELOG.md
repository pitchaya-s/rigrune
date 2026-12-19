# Changelog

## Unreleased

- Share a local, stateless MCP tool server across managed deployments. Review sharing by project or across projects, monitor clients and memory, and restart processes from the desktop or CLI. Dedicated remains the default.
- Consolidate matching MCP configurations, review incompatible entries and restore dedicated commands. Test a local connection and inspect the available tools.
- Build desktop and CLI packages for Arch Linux. Register the desktop launcher on first launch from Cargo, or run `rigrune install-launcher` manually.
- Check for published updates with `rigrune self-update` and upgrade a Cargo installation with the reviewed version.

## 0.1.0-alpha.1

RigRune's first Linux preview includes a standalone CLI and an optional desktop app.

- Organize skills, MCP servers, subagents, commands and hooks into collections. Search online directories and inspect files before installing them.
- Review changes before deploying to coding agents on this computer or over SSH. RigRune translates supported resources between harness formats and reports what it cannot carry over.
- Compare usage across multiple harnesses and up to 366 days of local records. Edit either date, choose daily or weekly bars and break down totals by model, project, machine, session or day.
- Track estimated monthly costs, inspect account quotas and switch saved sign-ins using the desktop keyring.

### Trying the alpha

Start with the [first deployment guide](https://pitchaya-s.github.io/rigrune/quickstart/) to try a sample skill. Review the target paths before applying changes to your own configuration. Usage history depends on the logs each harness retains. Cost estimates may differ from provider bills.

For a remote machine, install the same CLI version on both ends. The automatic SSH installer builds from the repository's current default branch.
