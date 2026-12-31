# Deploy and recover

A **deployment** puts a collection where one harness reads it. The destination can be the user's home or a registered project on a particular machine.

To deploy a few resources straight from the library, select them in **All resources** and choose **Deploy**. Pick or name the collection that keeps them together, then the harness and place. The review is the same as the one below.

## Choose links or copies

Open **Settings → Deployment** on the destination machine. The choice affects future skill deployments.

| Method | Behavior | Choose it when |
| --- | --- | --- |
| Live link | The target points at the source. Source edits are visible immediately. | You maintain one skill for several tools. |
| Copy | The target gets an independent snapshot. Update the deployment to distribute edits. | You want to review changes before a project receives them. |

The CLI equivalents are `rigrune deployment link` and `rigrune deployment copy`.

A live link leads to a folder on your machine, so it breaks for anyone who gets it from your repository. To commit what you deploy, turn on **Copy into projects** in the same settings, or run `rigrune deployment copy --projects`. Home keeps its live links. Links between two folders of the same project are relative, so you can commit those.

Some harnesses skip a link that leads out of a project. RigRune copies these resources even when you chose links, and the review says why:

| Harness | Copied into projects |
| --- | --- |
| Kilo Code | Everything |
| Antigravity | Skills and agents |
| GitHub Copilot | Instructions and rules |
| Cursor | Agents |
| Claude Code | Rules |

Gemini CLI skips every linked agent, so it gets copies of agents in Home too. If an earlier version of RigRune made such a link, the deployment shows an update, which replaces it.

### Keep deployments out of Git

In a Git repository, `git status` and your commits leave out what RigRune puts there. The project's `.gitignore` stays as it is, so nobody else sees the names of your tools. RigRune lists the files in `.git/info/exclude`, which Git reads like a `.gitignore` but never commits. It changes only its own lines there, and takes them out when you remove the deployment.

- Your team's files in the same folders stay visible, such as their own skills in `.claude/skills`.
- A file that is already in the repository can't be hidden. When RigRune adds a server to your team's `.mcp.json`, Git shows that change. The review lists such files under **Shown in Git**.
- As with any ignored file, `git pull` replaces a hidden one without asking when someone commits a file at the same path. `git clean -x` deletes it. What is in your library stays.

To see everything in Git, turn off **Hide from Git** in **Settings → Deployment**, or run `rigrune deployment show`. `rigrune deployment hide` hides it again. When you choose copies, they are visible until you turn this on, so that you can commit them.

### Git worktrees

A new worktree has only what's committed, so a deployment you didn't commit isn't in it. Pick what fits the resource:

- Deploy it to **Home**. Every worktree reads it.
- Turn on **Copy into projects**, deploy to the project and commit the result. Every new worktree has it.
- Leave it [out of Git](#keep-deployments-out-of-git). Claude Code uses the skills, agents and commands of the main checkout when the worktree has none of its own. For anything else, list the hidden files in [`.worktreeinclude`](https://code.claude.com/docs/en/worktrees), which Claude Code and the Codex app copy into the worktrees they create. Codex skips links, so use copies.

## Deploy to Home or a project

1. Open **Deploy** and choose **Home** or a project in the sidebar. Folders where you used Claude Code or Codex are listed under **Found on this computer**. For another one, choose **Add project** (**+** above the list).
2. Check **Deploy to**. It starts with the harnesses that you use there.
3. Choose **Add** beside a skill or a collection. What [suits the project best](projects.md#get-suggestions-from-your-library) comes first, then the collections that fit and the rest of your library. To find something in a large library, search for a technology, a collection or a skill.
4. To leave something out, select the collection to open it and clear its checkbox. When a search finds one skill in a collection, **Add only that one** leaves the others out.
5. Choose **Review**. Check paths, possible readers and anything left out on each machine, and [choose a version](#choose-between-versions) where a different one is already there.
6. Choose **Apply changes**. RigRune [tests new MCP servers](#test-before-deploying) first. The list comes back with the result, and **History** can undo it. A failure on one machine leaves successful changes on the others in place, and the review stays open to show it.

![A project with Next.js deployed, and the skills and MCP servers that suit it best, two of them staged](assets/deploy-light.png#only-light){ .preview loading=lazy }
![A project with Next.js deployed, and the skills and MCP servers that suit it best, two of them staged](assets/deploy-dark.png#only-dark){ .preview loading=lazy }

Each circle beside a collection is one harness. Select it to change only that harness. A dashed circle is a staged change, and **Clear all** discards those. **…** opens the other actions, such as a time limit.

Beside **Deploy to** is about how many tokens every session starts with in each harness, with what loads from Home, because each one lists the skills it has there. **+2.1k** is what the staged changes add. See [how much to add](projects.md#how-much-to-add).

### See every place in one grid

**Everywhere** shows what is deployed in several places side by side. It starts with every place that has a deployment. Choose others under **Place**.

![The deployment grid, with four collections against the harnesses in Home and two projects](assets/grid-light.png#only-light){ .preview loading=lazy }
![The deployment grid, with four collections against the harnesses in Home and two projects](assets/grid-dark.png#only-dark){ .preview loading=lazy }

Select a cell to deploy or remove a collection for one harness, or a row's name to deploy it to every harness in view. Existing deployments stay as they are. **Display** groups the rows by collection or location, picks which harnesses and collections appear, and also shows the collections that aren't deployed.

With several locations in view, select a collection to show or hide its locations. While they are hidden, its row says where it is: **1 of 3** means that it works in one of the three locations in view, and pointing at it lists them. With more than 10 collections, they start hidden. **Display → Expand all collections** opens them all.

### Deploy from the command line

For example, preview giving Claude Code the **Frontend** collection in the **shop** project for an hour.

```bash
rigrune deploy Frontend claude --project shop --minutes 60
```

It shows the changes and asks before it makes them. The desktop app or `rigrune expire` must process expired deployments. A time limit alone cannot remove files while neither is running.

## Choose between versions

A destination often holds a copy already. RigRune compares it with the one you're deploying before it changes anything.

| What is there | What happens |
| --- | --- |
| An identical copy | RigRune replaces it with the deployed one. MCP servers that match stay as they are, listed as **Already there**. |
| A different version | The review shows what would change. Choose **Keep existing** or **Replace**. |
| A different version that another deployment uses as its source | You can only keep it. |
| Another member of the same collection | It stays, and the review lists the other version as **Left out**. |
| A different one with the same name, from another collection | It stays, and the review lists the new one as **Left out**. |

When a collection holds two different versions that would go to the same place, the review asks which one to use. Everything you don't have to choose about deploys as usual.

The version you replace comes back when you remove the deployment. Until then it stays in **History**. RigRune asks again each time a different version turns up. It doesn't apply an earlier answer to new changes.

From the command line, `rigrune deploy` asks about each one and can show what differs. To answer in advance, name the resources. `--keep all` and `--replace all` cover the rest.

```bash
rigrune deploy Frontend claude --replace review --keep all
```

A check mark without a circle means **Already there**: the harness already reads the whole collection from where it is, so there is nothing to deploy.

`--adopt`, or **Also manage what is already here** under **Options**, is for resources that only exist at the destination. It moves skill folders into RigRune's library and leaves a live link in their place, and MCP servers can then be turned off with the collection. Selecting that check mark turns this option on.

## Remove a deployment

Select its circle, then choose **Review** and **Apply changes**. To clear a whole project or Home, choose **Remove all** beside **In this project** or **In Home**. From the command line, repeat the command that deployed it with `--disable`.

Removing a deployment leaves the harness as it was before:

- RigRune takes out only what it added. Settings and files you changed since stay.
- A skill, agent or MCP server that the deployment replaced comes back. The review lists it as **Put back**.
- Folders that RigRune made go away once they're empty.
- When you remove the last deployment on a machine, harnesses read each other's folders again. [Deployment isolation](#deployment-isolation) switches stay on for the next one.

Resources that you handed over with **Also manage what is already here** are different. Their skill folders now live in RigRune's library, so removing the deployment removes only the link. To move them back, undo that deployment in **History**, or copy the folder out of the library.

## Switch between profiles

A profile is a name for what is deployed in Home: which collections, in which harnesses, and what you left out. Make one for each kind of work, so a harness doesn't load skills and MCP servers you aren't using.

1. Deploy what you want for one kind of work. In the Deploy toolbar, open **Profiles** and choose **Save as new profile…**.
2. Change your deployments for the next kind of work, and save that too.
3. Choose a profile from the same menu to switch to it. The review shows what it removes and what it deploys.

```bash
rigrune profile save Frontend
rigrune profile Writing
rigrune profile
```

What both profiles have stays where it is. One undo takes the whole switch back. Projects keep their own deployments, and a deployment with a time limit stays until it ends.

If you deploy or remove something afterwards, the menu says that the profile changed. Save the changes to it, or choose it again to go back to what it had. Sessions that are open may need a restart.

For a collection you need only once, [start a harness with it](run.md) instead.

## Share instructions between harnesses

`CLAUDE.md`, `AGENTS.md` and other instruction files deploy like any other resource, under the name each harness reads. To keep one apart from any harness, put it in the `instructions/` folder of a [source](library.md#choose-what-to-scan), as in `~/dotfiles/instructions/everyday.md`. From there it also [syncs](sync.md) with your other computers when it is in a collection.

| Harness | In a project | At Home |
| --- | --- | --- |
| Claude Code | `CLAUDE.md` | `~/.claude/CLAUDE.md` |
| Gemini CLI | `GEMINI.md` | `~/.gemini/GEMINI.md` |
| Codex | `AGENTS.md` | `~/.codex/AGENTS.md` |
| OpenCode | `AGENTS.md` | `~/.config/opencode/AGENTS.md` |
| Kilo Code | `AGENTS.md` | `~/.config/kilo/AGENTS.md` |
| Kiro | `AGENTS.md` | `~/.kiro/steering/AGENTS.md` |
| Grok | `AGENTS.md` | `~/.grok/AGENTS.md` |
| Antigravity | `AGENTS.md` | `~/.gemini/config/AGENTS.md` |
| GitHub Copilot | `AGENTS.md` | `~/.copilot/copilot-instructions.md` |
| Cursor | `AGENTS.md` | Not supported |

Several harnesses read the same project file, so one `AGENTS.md` serves all of them and the review lists its other readers. A harness that already reads the original shows **Already read**. So does a `CLAUDE.md` or `GEMINI.md` that imports the original, for example with `@AGENTS.md`. Other harnesses may show an import as plain text, and the review warns **Check imports** when a file has one.

A harness reads one instruction file per place, so choose one when a collection holds several.

## Skills in shared folders

Each harness gets its own skill folder, but some harnesses also read other tools' folders.

| Folder | Written for | Also read by |
| --- | --- | --- |
| `.claude/skills` | Claude Code | OpenCode, Kilo Code, Grok, Cursor, and GitHub Copilot in a project |
| `.cursor/skills` | Cursor | Grok |
| `.codex/skills` | Codex | Cursor at home |
| `.agents/skills` | No harness. RigRune writes nothing here | Codex, GitHub Copilot, Kiro, Gemini CLI, OpenCode, Kilo Code, Grok, Antigravity and Cursor |

Codex skills go to `.codex/skills` and Antigravity project skills to `_agents/skills`, so they no longer appear in every harness that reads `.agents/skills`. Deployments made to `.agents/skills` by earlier versions show **Update available**. Update them to move the skills.

RigRune gives a harness no second copy of a skill it already reads, so the skill loads once. This includes skills that you or an installer put in `.agents/skills`. The review lists each one as **Already read**. In the grid, a collection of skills that a harness gets this way shows an arrow and the logo of the harness that provides it. Change it on that harness's column. When the collection also holds other resources, the cell shows a half-filled socket with the arrow and logo: it's off, but the harness already has the collection's skills. Turning the cell on adds the rest.

Removing the deployment that writes the shared folder takes the skill from the other harnesses too. The review warns **Loses skill**, and their cells show an update. Apply it to give them their own copy. When a harness has its own copy and the shared folder gains the same skill, the review warns **Duplicate skill**, and updating that harness removes its copy.

### Deployment isolation

The switches in **Settings → Deployment → Deployment isolation** start on. RigRune applies them when a deployment could expose resources to another installed harness. The review lists file changes. Your previous switch choices still apply. Turning Grok isolation on explicitly applies it immediately. With isolation on, the grid lets you select Grok separately even when Claude Code or Cursor is already selected. A skill copied into a folder by hand has no deployment deny rules. Resources shows the readers that the applied settings allow.

The switches affect discovery, including files you added yourself. Turning one off allows imports again, and so does removing the last deployment on the machine. Changes appear in History. Restart the harness after a change.

![Deployment isolation switches for OpenCode, GitHub Copilot, Kilo Code, Cursor and Grok](assets/skill-sharing-light.png#only-light){ .preview loading=lazy }
![Deployment isolation switches for OpenCode, GitHub Copilot, Kilo Code, Cursor and Grok](assets/skill-sharing-dark.png#only-dark){ .preview loading=lazy }

| Harness | What RigRune changes |
| --- | --- |
| GitHub Copilot | Adds `.claude/skills` to `ignoredSkillsLocations` in `~/.copilot/settings.json`. Copilot then skips that folder in every project, including skills you put there yourself, and RigRune gives it its own copies. Copilot CLI still imports project hooks, agents, commands, rules and some settings. Its `disabledHooks` uses individual content hashes. RigRune leaves unrelated hooks enabled. |
| Grok | Sets `skills`, `hooks`, `agents`, `rules`, `mcps` and `sessions` to `false` under `[compat.claude]` and `[compat.cursor]` in `~/.grok/config.toml`. The skills setting covers slash commands. The agents setting controls CLAUDE.md. Grok still discovers Claude subagents and project `.mcp.json` separately. The MCP setting covers `~/.claude.json` and Cursor MCP files. See the [Grok configuration reference](https://docs.grok.com/build/settings/reference). |
| OpenCode | Adds a `deny` rule under `permission.skill` in `~/.config/opencode/opencode.jsonc` for each skill RigRune deployed to other harnesses but not to OpenCode. A skill that OpenCode has anyway, in its own folder or in `.agents/skills`, stays. OpenCode 1 and 2 both read this file. When RigRune has put MCP servers in it, the rules go into `opencode.json` beside it, which OpenCode reads too. RigRune updates the rules with every deployment, and moves rules that 0.1.0-alpha.2 wrote to `config.json`, which OpenCode 2 ignores. |
| Kilo Code | Adds the same rules in `~/.config/kilo/config.json`. |
| Cursor | RigRune can't change this. In the Cursor app, turn off **Settings → Rules, Skills, Subagents → Include third-party Plugins, Skills, and other configs**. The Cursor CLI always reads Claude Code's skills. |

OpenCode and Kilo Code use skill deny rules by name. These rules leave `CLAUDE.md` discovery unchanged. Resources keeps both harnesses listed as possible readers of Claude instructions.

- A denied skill is left out of the skill list the model sees, and the skill tool refuses it. Typing `/name` still runs it.
- The rules apply everywhere. A skill deployed to OpenCode in any location stays visible in every project.
- A `"*": "allow"` rule in your own `opencode.json` comes later and overrides RigRune's rules. Remove it, since allow is already the default.

From the command line, use `rigrune compat HARNESS` to turn a switch on and `rigrune compat HARNESS --off` to turn it off. Both show a review and ask before they change anything.

## Deploy Claude Code MCP servers

Choose **Home** to add servers to the top-level `mcpServers` in `~/.claude.json`. Choose a project for its `.mcp.json`. When another server there has the same name, [choose which one to keep](#choose-between-versions).

RigRune manages only the servers it added. Claude Code, Codex and other harnesses can rewrite the rest of their settings at any time, and updating or removing the deployment keeps those changes.

### Test before deploying

After you choose **Apply changes**, RigRune tries each MCP server that a harness doesn't have yet, or whose settings changed, on the machine it goes to. A server on that machine has to start and list its tools, and one with an address has to answer. If they all work, the deployment goes ahead.

If one doesn't, you see its name, the reason and the last lines it wrote. Choose **Deploy anyway**, or go back to fix it first. For example, you may want to deploy a server before you install its program. **Skip the test** goes ahead without waiting.

`rigrune deploy` does the same and asks **Deploy it anyway? [Y/n]**. With `--yes` it prints the warning and goes on, `--no-test` leaves the test out, and so does `--apply`.

The test runs the server's command with your access to files, as a harness would, and never calls a tool. When a server doesn't start from the app or from another computer, RigRune tries it once more with the variables your shell sets in a terminal. For an address, a server that asks you to sign in counts as working, because RigRune sends no keys to it.

### Servers that need an API key

Keep the key in an environment variable and refer to it in the server's settings, as in this Claude Code entry:

```json
{
  "mcpServers": {
    "github": {
      "type": "http",
      "url": "https://api.githubcopilot.com/mcp/",
      "headers": { "Authorization": "Bearer ${GITHUB_TOKEN}" }
    }
  }
}
```

When you deploy the server, RigRune writes the reference the way each harness reads it. It never looks up the value.

| Harness | In `env` and `headers` | In `args` | Default values |
| --- | --- | --- | --- |
| Claude Code, Gemini CLI, GitHub Copilot and Grok | `${NAME}` | Yes | `${NAME:-default}` |
| Cursor | `${env:NAME}` | Yes | No |
| OpenCode and Kilo Code | `{env:NAME}` | Yes | No |
| Kiro | `${NAME}`, after you allow the variable in Kiro | No | No |
| Codex | `env_vars`, `bearer_token_env_var` and `env_http_headers` | No | No |
| Antigravity | Local servers get every variable. Headers can't use one | No | No |

`docker run -e NAME=${NAME}` works in every harness, because RigRune passes `NAME` to Docker instead.

A server that needs something its destination can't do is listed as **Left out**, with the reason. So is one with a key written in its settings. Replace the key with a reference, or [share the server](shared-mcp.md#enable-sharing) to keep the key in a private file.

Harnesses have their own names for how long to wait for a server, such as `startup_timeout_sec` in Codex. RigRune leaves those out for another harness, and the review lists them under **Not carried over**.

An address can carry options, such as `?read_only=true`. RigRune refuses one with something after `?` that could be a key, so send the key in a header. When an address has a long random part, as services that give each person their own do, you can deploy it on this computer but not share it in a collection.

The variable has to exist where the harness starts. A desktop app opened from a menu may not see what your shell sets.

## Share agents and commands between harnesses

Each harness keeps subagents and slash commands in its own format. When a collection reaches a harness that cannot read the original, RigRune writes a translation in that harness's format. The review lists each one as **Translate**.

| Harness | Agents in a project | Commands in a project |
| --- | --- | --- |
| Claude Code | `.claude/agents/NAME.md` | `.claude/commands/NAME.md` |
| Codex | `.codex/agents/NAME.toml` | Not supported |
| Gemini CLI | `.gemini/agents/NAME.md` | `.gemini/commands/NAME.toml` |
| GitHub Copilot | `.github/agents/NAME.agent.md` | Not supported |
| OpenCode | `.opencode/agents/NAME.md` | `.opencode/commands/NAME.md` |
| Kilo Code | `.kilo/agents/NAME.md` | `.kilo/commands/NAME.md` |
| Kiro | `.kiro/agents/NAME.json` | Not supported |
| Antigravity | `.agents/agents/NAME.md` | Not supported |
| Cursor | `.cursor/agents/NAME.md` | Not supported |

A Home destination uses each harness's home folder instead, such as `~/.codex/agents`. Agents and commands [installed from Discover](discover.md#install-agents-and-commands) are kept in Claude Code's format and translated the same way. Cursor and Grok can already read Claude Code agents, so the review shows **Already read** and writes nothing for them.

A translation keeps the name, description and instructions. The review lists every other field it drops under **Not carried over**. When the original limits its tools or permissions, the review also warns **Tool limits removed**. The translated agent can use every tool the target harness allows. Add the limits again in the target's own format if you need them.

Commands translate between Claude Code, Gemini CLI, OpenCode and Kilo Code. `$ARGUMENTS` becomes `{{args}}` for Gemini CLI and back again. A command is blocked if it would run differently after translation, for example when it:

- runs shell commands with `` !`…` `` or `!{…}`
- includes files with `@{…}`
- uses numbered or named arguments such as `$1`

Translate those by hand, or clear the item in the member list to deploy the rest.

Each translation starts with a comment that points back to the original. Edit the original rather than the translation. Updating the deployment then shows **Update translation**. Removing the deployment removes the translation. An [edited one](#when-deployed-files-change) stays unless you replace it.

## Share hooks between harnesses

A hook is a command a harness runs on an event, such as before a tool call or when a turn ends. RigRune lists each script as one hook, with every event that runs it. Hooks come from each harness's settings or hook folder, and from the `hooks/` folder of a library.

| Harness | Hooks in a project | At home |
| --- | --- | --- |
| Claude Code | `.claude/settings.json` | `~/.claude/settings.json` |
| Codex | `.codex/hooks.json` | `~/.codex/hooks.json` |
| Gemini CLI | `.gemini/settings.json` | `~/.gemini/settings.json` |
| Antigravity | `.agents/hooks.json` | `~/.gemini/config/hooks.json` |
| GitHub Copilot | `.github/hooks/NAME.json` | `~/.copilot/hooks/NAME.json` |
| Grok | `.grok/hooks/NAME.json` | `~/.grok/hooks/NAME.json` |
| Kiro | `.kiro/hooks/NAME.json` | `~/.kiro/hooks/NAME.json` |

RigRune also reads the hooks in Copilot's `settings.json`, at `.github/copilot/settings.json` in a project and `~/.copilot/settings.json` at home.

Where a harness keeps hooks in its settings file, RigRune adds its entries to that file and keeps the rest as it is, comments included. RigRune owns only the entries it added, so the harness can go on changing its other settings. Removing the deployment takes those entries out again.

Each harness gets the hook in its own terms. Event and tool names change to the target's, so `PreToolUse` on `Bash` becomes `BeforeTool` on `run_shell_command` for Gemini CLI. The review lists:

- **Not carried over** for events and settings the target lacks. An event the target doesn't have is left out. Copilot ignores context added by a `SessionStart` hook, and Grok ignores context from `SessionStart` and `UserPromptSubmit` hooks, so the review says so.
- **Wider match** where the target can't match as narrowly. Kiro matches whole tool categories, so a hook on `Edit` runs for every write tool there.

A matcher written as a pattern can't be translated to Gemini CLI, Antigravity or Kiro, so the review blocks it.

Gemini CLI, Antigravity, Grok and Kiro send hooks different input from Claude Code's, or name their tools and arguments their own way. For them RigRune wraps the command in `rigrune hook run`. It translates the input, sets `CLAUDE_PROJECT_DIR`, and translates the command's answer back. Keep RigRune installed where it was when you deployed. If you move it, update the deployment.

Codex sends Claude Code's input but doesn't set `CLAUDE_PROJECT_DIR`. In a command for Codex, RigRune writes `${CLAUDE_PROJECT_DIR:-$PWD}` instead, which falls back to the folder Codex runs the hook in.

Some hooks need no copy:

- With imports enabled, Cursor and Grok run the hooks in Claude Code's settings, and Copilot CLI runs a project's. The review shows **Already read** for them.
- A hook at home already runs in every project, so the same harness shows **Already read** in a project too. A second copy would run twice.
- Cursor runs Claude Code's hooks, so deploy to Claude Code instead.
- OpenCode runs hooks only as JavaScript plugins, and Kilo Code has none. The review lists the hook as **Left out** and deploys the collection’s other resources. It stays left out when you update the deployment. When other destinations can receive the hooks, a hook-only collection skips unsupported destinations in the batch.

Most harnesses run a project's hooks only once you trust the folder. Codex also asks you to trust each new or changed hook in `/hooks` before it runs it.

## Update a deployment

Links show an edited skill at once. Everything else needs an update: a collection that gained or lost resources, a copy or [translation](#share-agents-and-commands-between-harnesses) of a file you edited, a hook or MCP server that changed, and anything you [updated from GitHub](discover.md#update-what-you-installed). Those deployments show **Update available**, and a number on **Deploy** counts them.

Choose **Review updates** at the top to go through all of them in one review, or select a single circle.

From the command line, `rigrune deployments` shows where an update is waiting. Update everything in one review, or one deployment.

```bash
rigrune deployments
rigrune deploy --update
rigrune deploy Frontend claude --project shop
```

Use `--exclude NAME` to leave a resource out. It stays out on later updates unless you pass `--reset-exclusions`. Use `--remove` to take a deployment out again.

## When deployed files change

A harness, another tool or a person can edit or delete what you deployed. The Deploy page then shows **Update available**, and **Scan notices** names the file. Select the circle to update it.

| What happened | When you update | When you remove the deployment |
| --- | --- | --- |
| A copy, translation or MCP server was edited | The review shows the edit. Choose **Keep existing** or **Replace** | The edited version stays, listed as **Left in place** |
| It was deleted | RigRune adds it again | Nothing is left to remove |
| The original is gone | Links are removed. Copies, translations and servers stay as deployed | Removed as usual |

Keeping an edited version ends its deployment there. It's listed in your library again, and later updates leave it out. A replaced one moves to **History**.

If you delete or move a project's folder, the Deploy page marks the project and stops offering updates for it. Select its deployments to remove them, then remove the project under **Settings → Projects**. After a move, add the new folder and deploy the same collections there. Copies that match are [replaced for you](#choose-between-versions), and links that already lead to your library can be managed again.

Renaming or moving a collection doesn't touch its files. Its deployments and restore points follow the new name.

## Recover after an interruption

If a connection drops, the machine may already have applied the change. In **Deploy → Machines**, use **Check outcome** before retrying. The CLI equivalent is `rigrune outcome REVIEW_TOKEN` on that machine.

For a completed operation, open **History** and inspect the latest restore point. From the command line, `rigrune history` lists the changes and `rigrune undo` takes back the latest one after you confirm it. What a harness or another program has written to the same settings file since then stays. If it edited an entry that RigRune would take back, the undo stops and names the file.
