# Set up a project

There are two ways to give a project what it needs. RigRune can [suggest collections from your library](#get-suggestions-from-your-library) by what the project uses, or [install what the project's own file asks for](#install-what-a-project-asks-for).

## Get suggestions from your library

RigRune reads which frameworks, services and tools a project uses, and lists every collection in your library that fits, with the skills and MCP servers for something else left out. What people with the same technologies choose for their projects comes first.

1. Open **Deploy** and choose the project in the sidebar. Folders where you used Claude Code or Codex are listed under **Found on this computer**.
2. Look at **Suggested for this project**. The most common choices come first, such as **In 19% of projects with React: react-best-practices**. Select a collection to see what is in it, and tick or clear what you like.
3. Check **Deploy to**. It starts with the harnesses that you use in this project.
4. Choose **Add**, or **Add all** beside the heading.
5. Choose **Review**, then **Apply changes**. **History** can undo it.

```bash
cd ~/code/storefront
rigrune project suggest
rigrune project suggest --skip Docker         # a collection or a technology
rigrune project suggest --all                 # every project
rigrune project suggest --home                # what suits any project
```

![The suggestions for a project, with how many public projects have each, and one collection open](assets/suggest-light.png#only-light){ .preview loading=lazy }
![The suggestions for a project, with how many public projects have each, and one collection open](assets/suggest-dark.png#only-dark){ .preview loading=lazy }

Below them, **Not in your library** has common choices that you don't have. Choose **View** to read one in [Discover](discover.md) and install it.

**Home** has suggestions too: what many projects have whatever they are made of, such as a browser server or a skill for planning.

### How RigRune picks

- It reads package files such as `package.json`, `pyproject.toml`, `Cargo.toml` and `go.mod`, along with Dockerfiles, Compose files, GitHub workflows and Terraform files. It also looks at the names of files and the languages of the code. It doesn't read source code or `.env` files.
- It looks up what goes with those technologies in a table that comes with RigRune. The table counts about 7,700 public GitHub projects that list their skills in `skills-lock.json`, and 1,600 that list their MCP servers in `.mcp.json`. A skill has to be clearly more common with a technology than without it, for at least ten different people.
- A collection about something in the project fits. From **Desktop apps**, a project with Tauri gets what is about Tauri.
- So does a collection about a topic, such as **UI design**, when at least 10% of the projects with the same technologies choose something from it. From others you get only what they choose.
- It leaves out what is about something else. A project without axum gets **Rust** without the `axum` skill, and only one that uses Tauri gets `tauri-v2`, although many Rust projects have it.
- What already loads in the project, from Home or from its own files, isn't suggested again.

The percentages show what is popular, which isn't always what is best for you. In a test with 6,596 of those projects and a library of 17,000 resources, RigRune suggested 222 on average. That covered about half of what people had chosen from that library, and the first five collections covered 37%. The table counts these projects too, so yours may do a little worse.

RigRune does this on your machine and sends nothing.

### How much to add

The page says about how many tokens the collections take at the start of every session, because each harness lists the skills it has there. That list has a limit, so a project that uses a lot may fit more than its harness can take in:

- Claude Code lists skills in 1% of the model's context. When they don't fit, it [leaves out descriptions](https://code.claude.com/docs/en/skills), starting with the skills you use least, and may not notice when one of them would help. The page says when that happens with every model.
- Codex lists names and places in 2% of the context. When they don't fit, it [leaves out skills](https://learn.chatgpt.com/docs/build-skills) and shows a warning.

If you see this, add the first few collections instead of all, or clear what you don't need.

When the project starts to use something new, its collections appear in the list the next time you open it.

## Install what a project asks for

A project can say which skills, agents, commands and MCP servers it needs in a file named `apm.yml`. Whoever clones it installs them in one step, at the exact commits the file names. The format comes from [Agent Package Manager](https://microsoft.github.io/apm/) (APM), a command-line tool by Microsoft. RigRune reads and writes the file itself, so nobody needs APM, and people who use APM get the same resources from it.

1. Open **Discover → Project setup**. It lists the projects RigRune knows that have an `apm.yml`. For another one, enter its folder and choose **Review**.
2. Read what the file asks for, where each resource comes from, and [what it can do](discover.md#what-this-can-do). **Left out** says what RigRune can't install and why.
3. Choose **Install**. The resources go into a collection named after the project. Pick another one under **Collection** if you like.
4. Review the deployment to the harnesses that the file names and you use, then apply it. Only this project gets it.

```bash
cd ~/code/storefront
rigrune project install
rigrune project install ~/code/storefront --harness codex,claude --group Shop
```

![The review of a project's file, with skills from two repositories, a command, an MCP server and what they can do](assets/projects-light.png#only-light){ .preview loading=lazy }
![The review of a project's file, with skills from two repositories, a command, an MCP server and what they can do](assets/projects-dark.png#only-dark){ .preview loading=lazy }

If there is an `apm.lock.yaml`, RigRune installs the commits it names. Without it, a branch or a tag stands for its latest commit.

### When the file changes

Do the same again. RigRune compares the file, the collection and what both had last time.

| What happened | What RigRune does |
| --- | --- |
| The file has a new resource, or a newer version | Adds or updates it in the collection, and shows the lines that change |
| The file no longer has a resource | Takes it out of the collection |
| You changed a resource in your library | Keeps yours, and says so |
| You added something to the collection yourself | Leaves it there |
| Several projects ask for the same resource | Keeps one copy, until one of them wants another version |

## Write the file from a collection

1. Open the menu of a collection and choose **Save to a project…**.
2. Choose the project. For a new file, choose the harnesses it is for, or none to leave that open.
3. Read the lines that change, then choose **Save**.
4. Commit `apm.yml` and the `.apm` folder.

```bash
rigrune project save Frontend ~/code/storefront
rigrune project save Frontend ~/code/storefront --harness codex,claude
```

| Resource | How it is saved |
| --- | --- |
| Installed from GitHub and not changed since | Its repository, folder and commit, in `apm.yml` |
| A skill, agent or command that you wrote or changed | A copy in `.apm/skills`, `.apm/agents` or `.apm/prompts` |
| An MCP server | Its command or address, in `apm.yml`. Values that RigRune keeps private stay on your computer, and the file has only their names |
| A hook | Not saved, because `apm install` stops at hooks for some harnesses |
| Anything that seems to have a password, key or token in it | Not saved. The review names the line |

In a file that is there already, only the entries that differ change. Its comments, its scripts and everything else stay as they are. **History** and `rigrune undo` take the whole change back.

When someone else changes the file, run `rigrune project install` first, so that you don't save an older version over theirs. The review says when the project has another version of something you are about to replace.

## What RigRune can't install

The review lists these under **Left out**, each with the reason.

- Packages that aren't on GitHub, or that come from an APM registry.
- Packages from an APM marketplace, or with a range of versions, until `apm.lock.yaml` says which commit they are. The same goes for packages that other packages need. Run `apm install` once to write that file.
- Instructions. `apm compile` adds them to `AGENTS.md` and `CLAUDE.md`.
- MCP servers that connect over SSE, that a private registry lists, or that come inside a package.

APM doesn't know Kilo Code. To use the collection there, add `--harness kilo`, or [deploy it](deploy.md) yourself.

RigRune doesn't write `apm.lock.yaml`. If your team uses APM too, run `apm install` after you save, so that it updates that file.
