# Library and collections

Open **All resources** to see what RigRune found on the selected machine. Press **Ctrl+K** on any page to go straight to a resource, collection, page or machine. A resource can be a skill directory, an MCP server definition, an agent, command or hook, or a configuration file.

![The Frontend collection with browser-testing selected and the harnesses that read it listed](assets/library-light.png#only-light){ .preview loading=lazy }
![The Frontend collection with browser-testing selected and the harnesses that read it listed](assets/library-dark.png#only-dark){ .preview loading=lazy }

The example skill lives in a shared folder. **Harnesses that read it** lists the tools that can discover it there. It does not prove that a running session loaded it.

**Deployed through** shows each collection and destination that deployed the selected resource. The logos underneath identify the harnesses. **Home** applies across projects. A project path limits that deployment to the selected project.

Open a collection and choose **Deploy** to use it somewhere. Once it's deployed, the button reads **Deployed**. Choose it to review, update or remove the deployment. Hover over the button to see the harnesses and locations.

The name at the top shows the current view or collection. Hover over a shortened name to see it in full. Use the button at the top of each panel to hide it. Its button moves to the header so you can reopen it. Drag either divider or focus it and use the left and right arrow keys. RigRune remembers the widths on this device. Double-click a divider or press **Home** to reset it.

## Choose what to scan

| Location | When to use it | Where to configure it |
| --- | --- | --- |
| Home | Skills and settings a harness reads across projects | Settings → Resource folders and configured harness roots |
| Project | A repository with project-specific agent files | Settings → Projects |
| Source | A separate folder of reusable skills, agents, commands and instructions | Settings → Resource folders |

Register the project directory itself. For a source like `~/skills/review/SKILL.md`, add `~/skills`. If a folder has `skills/`, `agents/`, `commands/`, `instructions/` or `.mcp.json` inside, like a Claude Code plugin or a dotfiles repository, add the folder itself. RigRune rescans this computer when you return to its window. Press **F5** to rescan at any time, or after changes on another machine. If RigRune skips any paths, **Scan notices** appears at the bottom of the sidebar.

If `~/.claude/skills` or another harness folder links to your dotfiles, RigRune doesn't follow the link until you trust the folder it leads to. Open **Scan notices** and choose **Add folder**. In the terminal, `rigrune list` ends with the command that adds it.

```bash
rigrune path project "$HOME/work/shop"
rigrune collections Frontend
rigrune path source "$HOME/skills"
rigrune list --reader Codex,Cursor
rigrune list --location Home --location shop
rigrune list '#frontend'
rigrune list --kind Agent,Command
```

### Monorepos

Claude Code and Codex also load skills from the package you work in, such as `packages/web/.claude/skills`. When you add a repository, RigRune looks for packages with their own skills, agents, commands or MCP servers. They appear in **Settings → Projects** under **Inside your projects**, and `rigrune path project` prints the command that adds them. Each one becomes a project that you can browse and deploy to.

A project goes by the end of its path in the terminal, so `--project web` and `--project packages/web` both find it.

## Create a skill, agent or command

Choose **New** at the top of the library and pick a type. Skills and agents need a description, because a harness reads it to decide when to use them. Names use lowercase letters, digits and hyphens, which every harness accepts. A new resource joins the open collection unless you choose another.

RigRune keeps the file in its library folder and opens it in the editor. Replace the placeholder text, then choose **Review changes** to save. No harness reads the file until you choose **Deploy**.

```bash
rigrune create skill release-notes --description "Use when writing release notes" --group Writing
rigrune create command fix-issue
```

## Add an MCP server

Choose **New**, then **MCP server**, in the library or under **MCP servers**. Paste what the server's setup page gives you:

- a command, such as `npx -y @upstash/context7-mcp`
- an HTTPS URL
- a `claude mcp add`, `codex mcp add` or `gemini mcp add` line
- a JSON or TOML config with one or more servers

RigRune reads the text without running it, then shows each server's name and the variables it needs. Fill in the ones you use. Values such as API keys stay in a private file on this machine, and [harness settings only get a connection to the server](shared-mcp.md#edit-the-shared-config). They never reach collections you share or other machines.

RigRune names anything it leaves out, such as a timeout. For a request header with a key, it asks for the name of an [environment variable](deploy.md#servers-that-need-an-api-key) that holds the key, and writes `Authorization: Bearer ${GITHUB_TOKEN}`. The key itself is never stored. It refuses a key passed as an argument, because other programs can read arguments. Most servers also take the key as a variable, as in `API_KEY=… npx -y example-mcp`.

```bash
rigrune mcp add -- npx -y @upstash/context7-mcp
rigrune mcp add https://mcp.sentry.dev/mcp --group Work
rigrune mcp add --env GITHUB_TOKEN --preview < .mcp.json
```

`--env NAME` copies the value from your shell, so it stays out of your shell history. `--preview` shows what would be added and hides the values.

The command prints the resource ID and path, so you can open the file in your own editor.

## Copy something from a harness to the library

A skill or MCP server that you set up in a harness belongs to that harness. A collection with the server from `~/.codex/config.toml` points to Codex's settings, so editing or removing it there changes the collection too.

Right-click the row and choose **Copy to library**, or choose it under **Location** in the details. The library gets its own copy, with every file of a skill, and the collections use that copy from then on. The harness keeps what it has, and nothing is deployed or removed. This works for skills, agents, commands, hooks, instructions and MCP servers, in Home and in projects.

If a server has a value that looks like a secret, the library's copy keeps it in the same private file as [a server you add](#add-an-mcp-server).

```bash
rigrune copy review
rigrune copy ~/.codex/config.toml#docs
```

## Delete resources

Right-click a row and choose **Delete resource**, or open **More actions** (**…**) in the details pane. To delete several resources together, select their checkboxes and choose **Delete** in the toolbar.

Check the machine and paths in the dialog. Deleting a skill moves its entire folder into recovery storage. If the folder itself is a registered source, only `SKILL.md` moves. When another harness has a link to the skill or file, the dialog names the link and RigRune removes it too, because it would lead nowhere. Deleting an MCP server or hook from a shared config removes only its entry. For example, you can delete a local hook from Gemini’s `settings.json` while a deployed MCP server keeps using that file. To delete the entire file, first remove the deployments listed in the message. Remove deployments or links to the resource itself before deleting it.

![Delete resource dialog showing the entire browser-testing skill folder and the Never show again option](assets/delete-resource-light.png#only-light){ .preview loading=lazy }
![Delete resource dialog showing the entire browser-testing skill folder and the Never show again option](assets/delete-resource-dark.png#only-dark){ .preview loading=lazy }

Choose **Undo** after deletion or open **History → Restore previous state**. A batch restores in one step, including collection memberships, tags and favorites. If a harness or another program has written to the same settings file since, RigRune takes back only its own entries and keeps theirs. It stops when one of those entries was edited.

**Never show again** skips future deletion prompts on this device, including for connected machines. To bring them back, turn on **Settings → Interface → Confirm resource deletion**.

## Find duplicates

**Duplicates** appears in the sidebar when several resources have the same contents, even under different names. Copies stand next to each other there, and carry a **Duplicate** tag in the other views. Deployed copies don't count, and neither do MCP servers that already share one server. Select a copy to see where the others are. To keep one, delete the rest. For an MCP server in a harness, choose **Share one server** to [run one copy for every harness](shared-mcp.md#enable-sharing).

**Similar names** lists resources that share a name but have different contents. Choose **Compare** in the details pane to see the differences. **Replace** in that comparison makes one skill, agent or command the same as the other, and **History** can undo it.

```bash
rigrune list --duplicates
rigrune list --similar-names
```

## Organize resources

Use **Inbox** to find resources awaiting organization. The number beside the view name counts its resources, and reads **3 of 24** while a search or filter is on. To review suggested groupings for Inbox resources, choose **New collection** (**+** beside **Collections**) and then **Suggest collections**. Press **Ctrl+F** to search names, descriptions, tags and paths, combine filters and choose **Save filter** to revisit the same query. **Type**, **Harness** and **Scope** above the list each take several choices. A resource shows when it matches any of them, and **All types** clears the types. **Deployed** appears once you deploy a collection.

Create a collection with the **+** next to **Collections**, then drag a resource onto its name. A resource can belong to multiple collections. Removing a membership leaves the original file intact. To go to one of its collections, click the name in the **Collections** column, or in the details under **Deployed through** or **Collections**.

Click the collection name in the header once or double-click it in the sidebar to rename it. Press **Enter** or click away to save. Press **Esc** to cancel.

```bash
rigrune collection create Frontend review --icon palette
rigrune collection add Frontend reviewer
rigrune collections
rigrune organize
```

### Pin, sort and group collections

- **Pin:** right-click a collection and choose **Pin to top**. Pinned collections have their own section above the others. Choose **Unpin** to put one back.
- **Sort:** choose **…** beside **Collections**, then **Name**, **Most resources**, **Last used** or **Custom order**. In the custom order, drag a collection between two others, or right-click it and choose **Move up** or **Move down**. The Deploy page and the collection menus use the same order.
- **Folders:** choose **…** and then **New folder…**, name it and select the collections to put in it. To move one later, right-click it and choose **Move to folder…**, or drag it onto the folder. To take it out, drag it onto the **Collections** heading.

Click the arrow before a folder to open or close it. The sidebar and the Deploy page show the same folders open. With more than 40 collections, all folders start closed. In the grid on the Deploy page, a closed folder says how many collections inside it are deployed.

A folder is a collection too. Opening it shows everything inside, and deploying it deploys everything inside. A collection that you move keeps its icon, color, resources and deployments.

```bash
rigrune collection pin Frontend
rigrune collection move Rust Python --to Code
rigrune collection move Rust
```

Without `--to`, `move` puts the collection back at the top level. Commands also accept the short name of a collection in a folder, such as `Rust` for `Code/Rust`, when no other collection has that name.

To send resources to someone else, select them, or open **Collection actions** (**…**) for a whole collection, and choose **Share**. RigRune [takes out what looks like a secret](privacy.md#secrets) and says where. Read the text through for anything else that is private, then choose **Copy**. They paste it in **Discover → Import JSON**. If you manage other machines, you can send it straight to one of them from the same dialog. An MCP server with a key in its settings can't be shared. One that [refers to an environment variable](deploy.md#servers-that-need-an-api-key) can, and each person sets their own value.

`organize` suggests groupings without changing the catalog. A collection recipe can include other collections and saved filters or omit particular resources. Check memberships before [updating a deployment](deploy.md#update-a-deployment).

## Choose a collection icon

Click the icon before the collection name in the header, or right-click the collection in the sidebar and choose **Change collection icon…**. When creating a collection, use **Choose icon**.

Search by name or filter by icon library. Pick a color first if you want one, then select an icon to save both choices. **Apply color** changes only the color. **Automatic** restores the folder and keeps your color.

![Choosing a React icon for the Frontend collection](assets/collection-icon-light.png#only-light){ .preview loading=lazy }
![Choosing a React icon for the Frontend collection](assets/collection-icon-dark.png#only-dark){ .preview loading=lazy }

The CLI accepts an icon ID. Omit the ID to restore the folder.

```bash
rigrune collection icon Frontend react
rigrune collection icon Frontend
```

## Inspect and edit

Select a row and choose **Edit config** for an MCP server or hook, or **Edit file** for a whole file. The editor opens in the details pane. Choose **Full screen** for more room. Press **Esc** to return to it with your draft intact.

Check its path and readers before editing. Changes to a linked source can affect every reader immediately.

MCP servers and hooks share their files with other settings, so they open on **This entry**. It shows only that server's entry, or only the hook handlers that run that command. Edit an MCP entry there and saving changes nothing else in the file, comments included. Hook entries are read-only. Choose **Whole file** to see or edit the rest. From the terminal, add `--entry` to `rigrune inspect` and `rigrune edit`.

A [shared MCP server](shared-mcp.md#edit-the-shared-config) opens its shared config instead, in the app and in the terminal. A server that you turned off in a harness opens read-only, because its entry isn't in the file until you deploy its collection again.

Files that also hold sign-in and account details, such as `~/.claude.json`, stay closed by default. Their MCP entries still open and save on **This entry**, because the rest of the file stays hidden. Turn on **Settings → Privacy → Show private files** to read the whole file in the details pane. It always opens read-only, so change other settings in the harness or your own editor. From the terminal, add `--private` to `rigrune inspect`.

The harnesses that are listed follow the applied **Deployment isolation** settings for each resource and location. A harness that skips a Claude hook can still appear if you deploy a separate copy to it. Pending switches, manual Cursor preferences and individual shell overrides cannot be inferred from the switch alone.

To see whether harnesses open a skill when they should, [test it with prompts](skill-test.md).

From the terminal, `rigrune external review` opens a resource in your editor. To review an edit that a script prepared, inspect the resource, copy its revision and pass the new text.

```bash
rigrune inspect review
rigrune edit review --expected REVISION < draft.md
```

Use the same input for both edit commands. If the source changed in between, inspect it again and reconcile the draft.
