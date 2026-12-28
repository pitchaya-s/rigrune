# Set up a project

There are two ways to give a project what it needs. RigRune can [pick from your library](#get-suggestions-from-your-library) by what the project uses, or [install what the project's own file asks for](#install-what-a-project-asks-for).

## Get suggestions from your library

RigRune reads which frameworks, services and tools a project uses, and picks the skills and agents in your library that are about them. Each project gets a collection of its own, such as **Projects/storefront**, that is deployed only there.

1. Open **Deploy & sync → Deploy** and choose **Suggest for projects**. The list has the projects you added, and other folders where you used Claude Code or Codex.
2. Select a project. Each row is something the project uses, with the file that says so and what RigRune picked for it. To pick something else, choose **more** at the end of the row. To leave it out, clear the checkbox.
3. Check **Deploy to**. It starts with the harnesses that you use in this project.
4. Choose **Review**. To set up several projects at once, tick them in the list first.
5. Choose **Apply changes**. **History** can undo it.

```bash
cd ~/code/storefront
rigrune project suggest
rigrune project suggest --more                          # what else fits
rigrune project suggest --skip Docker --add stripe-cli
rigrune project suggest --all                           # every project
```

![The suggestions for a project, with what it uses, the file that says so and a skill for each](assets/suggest-light.png#only-light){ .preview loading=lazy }
![The suggestions for a project, with what it uses, the file that says so and a skill for each](assets/suggest-dark.png#only-dark){ .preview loading=lazy }

Suggestions only come from your library. For what your library has nothing about, the page has buttons that search [Discover](discover.md).

### How RigRune picks

- It reads package files such as `package.json`, `pyproject.toml`, `Cargo.toml` and `go.mod`, along with Dockerfiles, Compose files, GitHub workflows and Terraform files. It also looks at the names of files and the languages of the code. It doesn't read source code or `.env` files.
- It picks one resource for a technology, and at most 14 for a project. What the project is built on comes first. MCP servers are listed with the others, but you pick those yourself.
- Your favorites and skills made by the technology's own team are ahead of others. When several skills could fit, it also counts how many people installed each one from [skills.sh](https://skills.sh). You can [turn that lookup off](privacy.md#hosts-rigrune-contacts).
- What already loads in the project, from Home or from its own files, isn't suggested again.

The page says about how many tokens the picks take at the start of every session, because each harness lists the skills it has there.

### When the project changes

Come back whenever you like. RigRune only suggests something for what is new in the project. What you left out stays out, and what was for something the project no longer uses is marked for removal. The collection is like any other, so you can also add to it in the library.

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
