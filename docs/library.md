# Library and collections

Open **All resources** to see what RigRune found on the selected machine. A resource can be a skill directory, an MCP server definition, an agent, command or hook, or a configuration file.

![The Frontend collection with browser-testing selected and its potential readers listed](assets/library-light.png#only-light){ .preview loading=lazy }
![The Frontend collection with browser-testing selected and its potential readers listed](assets/library-dark.png#only-dark){ .preview loading=lazy }

The example skill lives in a shared folder. **Potential readers** lists tools that can discover it there. It does not prove that a running session loaded it.

## Choose what to scan

| Location | When to use it | Where to configure it |
| --- | --- | --- |
| Home | Skills and settings a harness reads across projects | Settings → Resource folders and configured harness roots |
| Project | A repository with project-specific agent files | Settings → Projects |
| Source | A separate folder of reusable skills | Settings → Resource folders |

Register the project directory itself. For a source like `~/skills/review/SKILL.md`, add `~/skills`. Rescan with **F5** after changing files outside RigRune. Open **Scan notices** to check for skipped paths.

```bash
rigrune path project "$HOME/work/shop"
rigrune path source "$HOME/skills"
rigrune list --reader Codex
rigrune list '#frontend'
rigrune list --kind Agent,Command
```

## Organize resources

Use **Inbox** to find resources awaiting organization. Press **Ctrl+K** to search, combine filters and choose **Save filter** to revisit the same query. Select several types above the list to see them together, or **All types** to clear them; types that don't fit the window move into **More**. **Similar names** helps locate possible duplicates. Compare the actual paths and contents before removing anything.

Create a collection with the **+** next to **Collections**, then drag a resource onto its name. A resource can belong to multiple collections. Removing a membership leaves the original file intact.

```bash
rigrune collection create Frontend
rigrune collection add Frontend "$HOME/skills/review"
rigrune collections
rigrune organize
```

`organize` suggests groupings without changing the catalog. A collection recipe can include other collections and saved filters or omit particular resources. Check memberships before [refreshing an assignment](deploy.md#refresh-an-assignment).

## Inspect and edit

Select a row to see details. Check its path and readers before editing. Changes to a linked source can affect every reader immediately.

To review a proposed edit from the terminal, inspect the resource, copy its current revision and prepare the replacement text as `draft.md`. Substitute the actual resource ID and revision below.

```bash
rigrune inspect RESOURCE_ID
rigrune edit RESOURCE_ID --expected REVISION < draft.md
rigrune edit RESOURCE_ID --expected REVISION --apply REVIEW_TOKEN < draft.md
```

Use the same input for both edit commands. If the source changed in between, inspect it again and reconcile the draft.
