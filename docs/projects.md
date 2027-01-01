# Set up a project

There are two ways to give a project what it needs. RigRune can [suggest what suits it from your library](#get-suggestions-from-your-library) by what the project uses, or [install what the project's own file asks for](#install-what-a-project-asks-for).

## Get suggestions from your library

RigRune reads which frameworks, services and tools a project uses. It picks the skills, agents and MCP servers in your library that suit it best, and lists every collection that fits, without what is for something else.

1. Open **Deploy** and choose the project in the sidebar. Folders where you used Claude Code or Codex are listed under **Found on this computer**.
2. Check **Deploy to**. It starts with the harnesses that you use in this project.
3. Look at **Suggested for this project**. These are single skills, agents and MCP servers, the best first, each with what in the project it is for. The list starts with ten, and **Show more** opens the rest. Choose **Add** beside one, or **Add all** for the whole list.
4. For more, look at **Collections that fit**. They have the rest of your library for this project. Select a collection to see what is in it, and tick or clear what you like. Then choose **Add**.
5. Choose **Review**, then **Apply changes**. **History** can undo it.

Beside the heading you choose how much to suggest. This device remembers it.

| Setting | What it suggests |
| --- | --- |
| **Few** | Guides to what the project is built on, and what at least 15% of the projects like it use |
| **Normal** | Everything that fits |
| **Many** | Also what is about a small part of the project, or what fewer projects like it use |

Adding one skill deploys its collection without the others. You can add those later from the same collection.

```bash
cd ~/code/storefront
rigrune project suggest
rigrune project suggest --best                # only what suits it best
rigrune project suggest --level few           # or normal, or many
rigrune project suggest --ask claude          # also what Claude Code would add
rigrune project suggest --skip Docker         # a collection, a resource or a technology
rigrune project suggest --all                 # every project
rigrune project suggest --home                # what suits any project
```

![The best skills and MCP servers for a project, each with what in the project it is for](assets/suggest-light.png#only-light){ .preview loading=lazy }
![The best skills and MCP servers for a project, each with what in the project it is for](assets/suggest-dark.png#only-dark){ .preview loading=lazy }

Below them, **Not in your library** has common choices that you don't have. Choose **View** to read one in [Discover](discover.md) and install it.

**Home** has suggestions too: what projects have whatever they are made of, such as a browser server or a skill for planning. **Few** has what at least 4% of all public projects use, **Normal** 3%, and **Many** 2%.

### Ask a harness for more

RigRune picks by rules, so it only knows what the rules cover. A terminal app is just Rust to it, and a library for sign-in tokens is just Haskell. When something is missing, have the model of a harness look through your library.

![The dialog that asks Codex for skills to add subscriptions, with a model chosen](assets/ask-light.png#only-light){ .preview loading=lazy }
![The dialog that asks Codex for skills to add subscriptions, with a model chosen](assets/ask-dark.png#only-dark){ .preview loading=lazy }

1. Open a project on the Deploy page and select **Ask harness** beside **Suggested for this project**.
2. Say what to look for. The text that is already there finds what suits the project and isn't suggested yet. Write your own when you know what you need, such as "I want to add subscriptions with a free trial".
3. Choose one of the harnesses installed there, its model, and the effort, which is how much the model thinks before it answers. The list has the models that the harness offers, and you can type another name. **Default** is what the harness's own settings say. Gemini CLI and Cursor have no option for the effort.
4. Turn on **Let it read the project** to have the model look through the code first. [That finds more, and takes about twice as long](#let-it-read-the-project).
5. Select **Ask**. The answer shows above the other suggestions, under **Suggested by Codex**, and nothing is added until you choose **Add**.

```bash
rigrune project suggest --ask claude
rigrune project suggest --ask codex --model gpt-6-luna --prompt "I want to add subscriptions with a free trial"
rigrune project suggest --ask claude --read
rigrune project suggest --ask codex --effort high
rigrune harness models codex                  # what --model can be
```

The model reads the names of your collections, chooses up to eight, and then picks from what is in them: up to ten resources, or 30 when you say what to look for. It runs in an empty folder where it can only read, like a [skill test](skill-test.md), for two short sessions of about ten seconds each. They use your quota. Until you choose something else, Claude Code uses its small model, Haiku, and Codex works with low effort, or medium when it reads the project. Those two don't keep the sessions.

The provider of the harness gets what you wrote, the start of the project's README, its package names, the names in its top folder, and names and descriptions from your library. RigRune takes out what looks like a secret in the project first. **What else it gets** shows the part about the project.

#### Let it read the project

This is off until you turn it on, because the provider of the harness then gets every file that the model opens. The harness works in a copy of the project, which RigRune deletes afterwards. The copy has up to 4,000 text files of at most 200 KB each, without:

- what Git ignores
- hidden files and folders, except GitHub workflows
- `.env` files, keys and other files that usually hold secrets
- anything in the other files that looks like a secret

The harness can't change files or open web pages, and it doesn't load the project's own instructions, hooks or MCP servers. Some, such as Codex, could read other files on this computer too, so RigRune tells it to stay in the copy.

We compared both ways on 30 public projects, picked at random. Two models judged the suggestions, without knowing where they came from. The first number is from Claude Haiku, the second from GPT-6 Luna:

| | Suits the project, on average | Is about something else | Takes |
| --- | --- | --- | --- |
| Claude Code | 3.1, 3.3 suggestions | 5%, 5% | 13 seconds |
| Claude Code, reading the project | 3.8, 4.2 suggestions | 5%, 4% | 19 seconds |
| Codex | 3.0, 3.3 suggestions | 12%, 10% | 8 seconds |
| Codex, reading the project | 3.0, 3.5 suggestions | 3%, 3% | 16 seconds |

So Claude Code finds more when it reads the project, and Codex makes fewer mistakes. With low effort, reading made no difference for Codex.

### How RigRune picks

- It reads package files such as `package.json`, `pyproject.toml`, `Cargo.toml` and `go.mod`, along with Dockerfiles, Compose files, GitHub workflows and Terraform files. It also looks at the names of files and the languages of the code. It doesn't read source code or `.env` files.
- It compares each skill, agent, command and MCP server with that: which technologies its name, description and collection are about, whether the project has them, and who made it. A guide to a technology in the project counts more than something about a part of it.
- It looks up what goes with those technologies in [a table of what public projects use](#where-the-percentages-come-from).
- Guides to what is in the project come first, above all those that many people choose. What says more about the project goes before what most projects have, so LiveKit comes before Docker. A third guide to React comes after the first one to Stripe.
- A collection about something in the project fits. From **Desktop apps**, a project with Tauri gets what is about Tauri.
- From a collection about a topic, such as **UI design**, you get what at least 10% of the projects with the same technologies choose. **Many** has all of it when at least 20% choose something there.
- Using one part of a cloud isn't a reason for all of it. A project with an S3 bucket gets what is about S3, and the whole **AWS** collection only with **Many**.
- It leaves out what is about something else. A project without axum gets **Rust** without the `axum` skill, and only one that uses Tauri gets `tauri-v2`, although many Rust projects have it.
- What already loads in the project, from Home or from its own files, isn't suggested again.

It isn't always right. We tested the rules with a library of 17,800 resources and 97 public projects, picked at random, that nobody had looked at while the rules were written. Two models judged the suggestions, without knowing where they came from. The first number is from Claude Haiku, the second from GPT-6 Luna:

| | Suits the project | Could help | Is about something else |
| --- | --- | --- | --- |
| The 12 best | 65%, 47% | 20%, 48% | 15%, 5% |
| The rest of the collections that fit | 46%, 13% | 32%, 68% | 22%, 19% |
| What Claude Code adds when you ask (32 of the projects) | 56%, 57% | 31%, 41% | 12%, 2% |
| What Codex adds (the same 32) | 62%, 61% | 27%, 37% | 11%, 2% |

So look at the list before you add all of it. The percentages beside a suggestion show what is popular, which isn't always what is best for you.

RigRune does this on your machine and sends nothing about your project, unless you ask a harness.

### Where the percentages come from

Some projects list their skills in `skills-lock.json` and their MCP servers in `.mcp.json`. When RigRune says that 17% of projects with Better Auth have a skill, it's 17% of the public projects on GitHub that have such a list and use Better Auth.

- **Every project has the same chance to be counted.** A job on GitHub takes random moments of the past month every night, and looks at all projects that were last changed at one of them. About one in 140 has a list.
- **Each person has one vote for a technology**, however many projects they have. Accounts younger than 90 days have none, so new accounts can't make a skill popular.
- **At least ten people have to choose something.** It also has to be clearly more common with the technology than without it.
- **Lists of more than 40 don't count.** Nobody chose those one by one.
- **Not in your library** only offers a skill when its author has a project with at least 100 stars. A new MCP server isn't offered until it has been checked for a release of RigRune, because it runs on your computer.

RigRune downloads the newest table when you look at suggestions, at most once a week. Everyone gets [the same file](https://github.com/pitchaya-s/rigrune/tree/data), and without a connection the last one stays in use. To keep the table that RigRune came with, turn off **Update suggestions** in **Settings → Privacy**, or run:

```bash
rigrune settings set suggestions:update off
```

### How much to add

Beside **Deploy to** is about how many tokens every session starts with in each harness, because each one lists the skills it has there. The number follows what you add and stays in view, and **+2.1k** is what the staged changes add. Each skill and collection shows its own.

That list has a limit, so a project that uses a lot may fit more than its harness can take in:

- Claude Code lists skills in 1% of the model's context. When they don't fit, it [leaves out descriptions](https://code.claude.com/docs/en/skills), starting with the skills you use least, and may not notice when one of them would help. The page says when that happens with every model.
- Codex lists names and places in 2% of the context. When they don't fit, it [leaves out skills](https://learn.chatgpt.com/docs/build-skills) and shows a warning.

If you see this, add what is under **Suggested for this project** instead of whole collections, or clear what you don't need.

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
