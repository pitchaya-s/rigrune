# Changelog

## Unreleased

- [Ask any harness for more suggestions](https://pitchaya-s.github.io/rigrune/projects/#ask-a-harness-for-more), with the model you want and in your own words. **Ask harness**, now beside **Suggested for this project** on the Deploy page, replaces the buttons for each one below the suggestions. Write what to look for, such as "I want to add subscriptions with a free trial", and it lists up to 30 resources from your library for that. In the terminal, `rigrune project suggest --ask` has `--model` and `--prompt`.
- [Let it read the project](https://pitchaya-s.github.io/rigrune/projects/#let-it-read-the-project) in **Ask harness** has the model look through the code before it chooses. In a test on 30 public projects, Claude Code found about a quarter more that suits them, and Codex suggested less that doesn't. It is off until you turn it on, and the harness gets a copy of the text files, without keys and what Git ignores. In the terminal, add `--read`.
- Choose the effort beside the model, in **Ask harness** and in **Test with prompts**, or with `--effort`. Until now, asking Codex always used low effort. It still does by default, or medium when it reads the project. Gemini CLI and Cursor have no such option.
- **Test with prompts** can use another model than the default one in each harness, and so can `rigrune test` with `--model`.
- The model in **Config** comes from a list of what the harness offers, instead of only a text field. `rigrune harness models codex` prints that list.
- Codex no longer searches the web while it answers **Ask harness** or tests a skill.
- When a harness can't answer, RigRune shows its reason, such as a used-up limit. With Codex it showed the end of the question.
- [How many tokens every session starts with](https://pitchaya-s.github.io/rigrune/projects/#how-much-to-add) stands out on the Deploy page. It is in large type beside **Deploy to**, stays in view while you scroll, and shows what your staged changes add. Every suggested skill has its own number too.
- Pages say less. Sentences that repeated the heading or the controls below them are gone from Deploy, Discover, Settings, Usage and the dialogs, and the ones that warn you or explain a consequence are shorter.
- **Few**, **Normal** and **Many** differ in how well something has to fit, and no longer in how many there can be. They stopped at 5, 30 and 60 single resources, which hid some that many projects use. On **Home**, **Normal** and **Many** no longer give the same.
- The percentages beside suggestions [stay up to date](https://pitchaya-s.github.io/rigrune/projects/#where-the-percentages-come-from). A job on GitHub counts more public projects every night, and RigRune downloads the new table once a week. Turn this off with **Update suggestions** in **Settings → Privacy**.
- The count is fairer. It takes public projects at random, each person has one vote, and accounts younger than 90 days have none.
- **Add all** on the Deploy page adds every suggestion in its section and says how many they are. It was **Add these 10**, which left out what **Show more** opens.
- A review says **Hide** and how many skills when a harness such as Kilo Code or OpenCode won't show what you only deploy to others. Their names are on two lines until you open the row. They filled a narrow column down the page.

## 0.1.0-beta.11

Better suggestions for each project, which work on the Deploy page again.

- Suggestions show on the Deploy page again. In 0.1.0-beta.10 none did, for Home or any project, and a project said **RigRune found no package files or code here that it knows**. `rigrune project suggest` wasn't affected.
- [Suggestions for a project](https://pitchaya-s.github.io/rigrune/projects/#how-rigrune-picks) start with the single skills, agents and MCP servers that suit it best, up to 30, each with what in the project it is for. Add one, or the ten best at once. A project with Next.js, Supabase and Stripe gets the best guide to each instead of three long collections. In the terminal, they come first in `rigrune project suggest`, and `--best` deploys only those.
- Below them is every collection that fits, and not only what is popular. A Rust project gets the whole **Rust** collection instead of its two most common skills, without `axum` when it doesn't use axum. They are one list now, and `rigrune project suggest` no longer has `--more`. The page also says when everything suggested is there already, and when a project has more skills than Claude Code can list with descriptions.
- Choose how much to suggest: **Few**, **Normal** or **Many**, beside the heading on the Deploy page, or with `rigrune project suggest --level`.
- [Ask a harness for more](https://pitchaya-s.github.io/rigrune/projects/#ask-a-harness-for-more) when something is missing. **Ask Claude Code**, or any other harness you have, looks through your library for what no rule knows, and lists up to ten more to add. In the terminal, use `rigrune project suggest --ask claude`. It uses your quota, and only starts when you ask.
- Suggestions know about 280 more products and libraries, such as LiveKit, Pipecat, Temporal, Airflow, CrewAI, TanStack Query, Three.js, pandas, the Vercel AI SDK, axum and Zustand. Projects in LaTeX, Verilog, Julia, Fortran, F# or YARA get suggestions too, and so do browser extensions. They also know that Supabase and Neon are Postgres, and that a project uses the language its packages are for.
- When a project already has most of a collection, it isn't suggested again. If something in it fits that you don't have, **Add 3 more that fit** adds only that.
- **Machines** shows a new offline list and a finished change at once. "Today" and "Yesterday" change at midnight while a page stays open.

## 0.1.0-beta.10

A faster app, suggestions based on what public projects use, and deployments that stay out of Git.

- The app reacts faster, most of all with a large library. With 17,000 resources, adding a favorite, opening a collection, ticking a row, opening **Organize** or switching pages now shows within a tenth of a second. **Organize** took about a second, and a favorite a quarter of one. Lists only draw the rows you can see, so all of them scroll to the end without **Show more**.
- Changes to the library of another computer take about 0.2 seconds instead of 1.1, and a deployment 0.7 instead of 2, over a connection with a 40 ms delay. The app keeps RigRune running there while you work, so it doesn't read the library again each time. Update both computers for this. See [Remote machines](https://pitchaya-s.github.io/rigrune/privacy/#remote-machines).
- Deploying and undoing take half as long on this computer, and organizing a quarter.
- Settings close with Escape, and other panels open, while a change is still being saved. The app ignored you until then.
- What you deploy into a project stays out of Git, only on your computer. `git status` and commits leave it out, and the project's `.gitignore` doesn't change, so nobody sees which tools you use. This also hides what you deployed before. RigRune lists the files in `.git/info/exclude` and takes them out with the deployment. The review names files that Git still shows because the repository has them already. Copies that you chose for committing stay visible. Change it with **Hide from Git** in **Settings → Deployment**, or `rigrune deployment show`. See [Keep deployments out of Git](https://pitchaya-s.github.io/rigrune/deploy/#keep-deployments-out-of-git).
- Resources in projects load in every harness. Kilo Code skips links that lead out of a project, as Antigravity does for skills and agents, GitHub Copilot for instructions and rules, Cursor for agents and Claude Code for rules. Gemini CLI skips linked agents everywhere. RigRune said these were deployed, but they never loaded. They are copies now. Existing ones show an update that replaces the link.
- More accurate [suggestions for a project](https://pitchaya-s.github.io/rigrune/projects/#how-rigrune-picks). They come from what about 7,700 public projects with the same technologies chose, and each says how common it is, such as **in 19% of projects with React**. Only those are ticked in a collection, and the rest of it is a click away. In a test on those projects, RigRune suggests 23 resources instead of 143, and one in nine is something the project really uses, instead of one in sixty. **Home** has suggestions now, and **Not in your library** shows what similar projects have and you don't. In the terminal, `rigrune project suggest` has `--more` and `--home`.
- **For you** in Discover starts with what projects like yours use most and your library doesn't have. The other recommendations follow what your harnesses load, instead of a whole library that may have thousands of resources you don't use. `rigrune recommend` does the same.
- Hold back single changes in a [sync](https://pitchaya-s.github.io/rigrune/sync/#hold-changes-back). Every change in the review has a checkbox, for what comes in and what goes out. Untick one, and the rest syncs without it. It stays on hold until you tick it again. In the terminal, use `rigrune sync --hold` and `--unhold`, or answer `h` in the review.
- **Git sync** is in the sidebar of the **Library** now, because it keeps your collections the same on every computer. It was under **Deploy**.
- Copy a skill, MCP server or any other resource from a harness or project to the library. The collections use the library's copy from then on, so changing the harness's settings no longer changes the collection. Right-click a row and choose **Copy to library**, or run `rigrune copy`. See [Copy something from a harness to the library](https://pitchaya-s.github.io/rigrune/library/#copy-something-from-a-harness-to-the-library).
- Search the collections when you organize a resource. With hundreds of collections, the dialog was a long list to scroll through. The ones the resource is in come first, and **New collection** starts with what you searched for.
- A dialog puts the cursor in its first field when it opens. It was on **Close**.
- What you drag stays at the pointer. It drifted away with a **UI size** other than 100%, and fell behind when you moved fast.
- The window no longer scrolls past its end into a blank area.

## 0.1.0-beta.9

A new layout with a sidebar for each area, and a Deploy page for libraries with hundreds of collections.

- A new layout. A strip on the left has **Library**, **Discover**, **Deploy**, **Sessions** and **Usage**, and the sidebar beside it belongs to the area you are in. Before, the sidebar listed your collections on every page, also where they had no use. Every page has the same header now, with its search and filters below it. What were tabs moved into the sidebar: **Config**, **Permissions**, **Machines**, **Compare machines** and **Git sync** are under Deploy, and **Context**, **Budgets** and a page for each account are under Usage. **MCP servers** is part of the library. **Usage → Harnesses** replaces the **Show harness details** switch. The strip takes your accent color, in a tone for the light and one for the dark theme.
- A new Deploy page for large libraries. Choose Home or a project in the sidebar to see what it has, what suits it and the rest of your library. Search for a technology, a collection or a skill, open a collection to leave parts of it out, and choose **Add**. The harnesses to deploy to are chosen once for the place, and the page says about how many tokens its collections take at the start of a session. The grid is now under **Everywhere**. It shows what is deployed in every place side by side, and lists collections that aren't deployed only when you turn that on under **Display**. See [Deploy to Home or a project](https://pitchaya-s.github.io/rigrune/deploy/#deploy-to-home-or-a-project).
- Suggestions for a project are whole collections from your library, each with what it is about and the file that says so, on the project's own page. **Suggest for projects** picked one skill for each technology and put them in a new collection, which left out most of what you had. Collections that it made under **Projects** stay, like any other. When a collection is about several things, only what fits is ticked. RigRune no longer asks skills.sh for install counts. In `rigrune project suggest`, `--add`, `--more` and `--offline` are gone. See [Get suggestions from your library](https://pitchaya-s.github.io/rigrune/projects/#get-suggestions-from-your-library).
- Deploy collections that share a skill in one review. RigRune stopped with **Two of these changes share … Review them separately**. When two collections have different skills with the same name, the first one stays and the review lists the other as **Left out**, instead of refusing all of it.
- A review groups links and copies that go to one folder, such as **42 in ~/code/shop/.claude/skills**. Open the row to see each one.
- Deploying an MCP server tests it first. If it doesn't start or its address doesn't answer, RigRune says why, shows what the server wrote, and asks whether to deploy it anyway, with yes as the default. It only tries servers that are new in a harness or changed. **Skip the test** or `--no-test` goes ahead without it. See [Test before deploying](https://pitchaya-s.github.io/rigrune/deploy/#test-before-deploying).
- An MCP server that starts from a full path syncs. A path in your home folder, in the program or its arguments, becomes the home folder of each computer, and others such as `/opt/tools/docs` stay as they are. It stayed behind with **a path other machines may not have**. The review and the server's details say when the program isn't installed on this computer. Update every computer that syncs, because older versions skip these servers. See [MCP servers that start from a full path](https://pitchaya-s.github.io/rigrune/sync/#mcp-servers-that-start-from-a-full-path).
- Open any change in a [sync review](https://pitchaya-s.github.io/rigrune/sync/#sync-your-changes). A collection shows which resources go in or out, its new icon, and the harnesses it is deployed to on another computer. Collections had no arrow, so their icons sat too far to the right with nothing to open. Files that were too many to show, and those of a resource that goes away, load when you open the row.
- Dragging a resource, collection or harness shows a small label at the pointer. On Linux with a HiDPI screen, the whole row followed the pointer at twice its size.
- Click a collection in the **Collections** column, or under **Deployed through** in the details, to open it. The resource stays selected, and the sidebar scrolls to the collection.
- Delete a skill or file that other harnesses have a link to, as `npx skills` sets them up. RigRune stopped with **Remove links to … before deleting it** and didn't say where they are. It now names them in the dialog and removes them too. **Undo** brings everything back.
- Instructions in the `instructions` folder of a source sync, and go along when you share their collection or copy it to another computer. They stayed behind with **Instructions files stay on each computer**, like a harness's own `CLAUDE.md`, which still does. Update every computer that syncs, because older versions skip them.
- An MCP server with a timeout, such as `startup_timeout_sec` in Codex, syncs and copies to other computers and harnesses. It stayed behind with **settings can't be copied. Share this server under MCP servers**, also when it was shared already. The timeout stays on the harness it is for, and the review of a deployment lists it under **Not carried over**.
- A shared MCP server syncs with its shared config only. The settings that a harness keeps for it no longer hold it back.
- A server that starts from a program in `~/.local/bin` or `~/.cargo/bin` syncs by its name, also when you open RigRune from a menu that doesn't have those folders on its PATH.
- A deployment grid that is wider than its page scrolls on its own. It also put a scrollbar under the whole window.

## 0.1.0-beta.8

Set up each project with what suits it from your library, and use Sessions again after OpenCode updates to version 2.

- Get suggestions for each project. RigRune reads what a project uses, such as Next.js, Stripe or Terraform, and picks what is about it from your library, with a reason for each. Every project gets a collection of its own that is deployed only there, after a review, and you can set up several at once. Later it only suggests something for what is new in the project. Open **Deploy & sync → Deploy → Suggest for projects**, or run `rigrune project suggest`. See [Get suggestions from your library](https://pitchaya-s.github.io/rigrune/projects/#get-suggestions-from-your-library).
- [Sessions](https://pitchaya-s.github.io/rigrune/sessions/) works after OpenCode updates to version 2. It stopped with **UNIQUE constraint failed: sources.name**, because OpenCode 2 copies your older sessions and keeps the originals. They now show once, with the answers that OpenCode 2 wrote, and without the sessions you deleted there. RigRune reads all session logs again the first time.
- **Sessions** and **Memory** are tabs of one page, **Sessions & memory**. A search stays when you switch between them.
- An MCP server that you turned off in a harness, by removing its deployment, still syncs and copies to other computers. It stayed behind with **Re-enable the original server before copying it**. You can also change how it's shared, and its page says **Turned off in this file** instead of **Still starts its own copy**.
- A shared MCP server uses its shared config everywhere. The library lists it once, with the readers and collections of all its entries, instead of once for each harness. It shows **Shared config** as its location, and **Edit config**, `rigrune inspect` and `rigrune edit` open that. They went to the settings of the harness you shared it from, and opened all of `~/.codex/config.toml` after you removed the server from Codex.
- **Edit config** on a server that you turned off in a harness shows its own entry, from the backup, instead of the whole settings file.
- Delete an MCP server that you turned off in a harness, or another one in the same file. RigRune stopped with **is managed by RigRune. Remove its managed entries before deleting it**, with nothing left to remove.
- An MCP server that starts from a full path, such as `/home/me/.local/bin/docs`, syncs as `docs` when your PATH finds the same program. See [What stays on each computer](https://pitchaya-s.github.io/rigrune/sync/#what-stays-on-each-computer).

## 0.1.0-beta.7

Share an MCP server between harnesses without deploying it, see which resources you have twice, and work with a large library on another machine without the long waits.

- Sharing an MCP server connects the entries in your harnesses' own settings at once. Before, an entry in `~/.codex/config.toml` or `~/.claude.json` kept starting its own copy until you deployed the server over it. RigRune now also ticks every other entry that starts the same server, so they join in the same review, and two servers that were shared separately can become one. **Dedicated** gives each file its original text back. `rigrune mcp mode` does the same, and `--alone` leaves the others out. See [Share an MCP server](https://pitchaya-s.github.io/rigrune/shared-mcp/#enable-sharing).
- Servers in a project's `.vscode/mcp.json` can share too.
- Codex shares a server's process with the other harnesses. It puts a folder of its own first in `PATH`, and RigRune started another process for every different `PATH`. Now only the program that `PATH` finds counts, so agents started from different terminals share too.
- Deploying a shared server no longer asks about the same server in the harness's own settings. It leaves a connected entry alone and replaces one that still starts its own copy.
- See which resources you have twice. **Duplicates** in the sidebar lists skills, agents, commands, hooks and MCP servers with the same contents, even under different names, and they carry a **Duplicate** tag in the other views. An MCP server that a harness starts offers **Share one server** there. `rigrune list --duplicates` lists the same ones. It used to list resources that share a name, which is now `--similar-names`. See [Find duplicates](https://pitchaya-s.github.io/rigrune/library/#find-duplicates).
- Actions on another machine take about a second on a slow connection. With 17,000 resources they took about 18, because each one sent the whole library again. RigRune now sends only what changed, compressed, and keeps the SSH connection open for 10 minutes. Update both computers for this. See [Remote machines](https://pitchaya-s.github.io/rigrune/privacy/#remote-machines) for what it keeps.
- Reading a library uses every processor core and takes about a third of the time. Comparing machines, deploying and undoing are faster too.
- Favorites, tags, pins and other changes in the library show at once, and RigRune saves them in the background. You can change the next one without waiting.
- **Deploy & sync** and **Discover** open without freezing the window in a large library. The Deploy page draws 150 collections at first.
- Deploy MCP servers to OpenCode and skills to other harnesses when OpenCode's settings are in `opencode.jsonc`. RigRune stopped with **are the same file through a link. Review them separately**, or with **RigRune manages opencode.jsonc** when the servers were there first.

## 0.1.0-beta.6

Set up every harness with one config, see when your limits reset and carry on in another harness when they run out, and connect to machines with large libraries.

- One config for every harness. Choose effort, approvals, sandbox, web search, telemetry, credit in commits, theme and 16 more settings once, and RigRune writes them into the settings of all ten harnesses, under the names and values they have there. A harness can have a value of its own. The page shows what each one has now, which ones differ, and why one can't have a setting. Open **Deploy & sync → Config**, or run `rigrune config set effort high`. See [One config](https://pitchaya-s.github.io/rigrune/config/).
- [Sync](https://pitchaya-s.github.io/rigrune/sync/#change-what-syncs) takes the config to your other computers. It is on for a new repository that gets all collections. For one that is already connected, choose **Change what syncs**.
- **Permissions** no longer adds rules for Cursor when `cursor-agent` has switched to Grok. Nothing read them, and Grok's own rules count then.
- Each account shows whether its limits last until they reset, at the pace you use them. **Reset history** and `rigrune account resets codex` show when they refilled before, early or on time, and how much you left unused. Codex's own logs fill in the past. See [Limits and resets](https://pitchaya-s.github.io/rigrune/accounts/#limits-and-resets).
- See the resets that OpenAI saved on your Codex account and when they expire, and use one with **Use reset…** or `rigrune account use-reset codex`. If the answer gets lost, a second try can't use a second reset. RigRune warns you three days before one expires.
- `rigrune run codex --or claude` uses Claude Code when Codex has used up its limits, and `--wait` waits until they reset. `--with` is optional with either of them. See [When your limits are used up](https://pitchaya-s.github.io/rigrune/run/#when-your-limits-are-used-up).
- On the Deploy page, a collection takes one row when several locations are in view. Select it to show its locations. While they are hidden, the row says for each harness where the collection is, such as **1 of 3**. With more than 10 collections, they start hidden.
- Limits of Claude Code and Kiro show how long until they reset, and sort under **Next reset**. RigRune only had the date in words before.
- **Add machine** and `rigrune machine update` install the released version that this computer runs. They used to build the development version from GitHub. A machine with the desktop app keeps it, and one that is ahead of this computer isn't changed.
- Pairing and connecting work with a large library on the other machine. Above 16 MB, at about 11,000 resources, they stopped with **Connection failed. Verify the SSH alias, host key, login and remote RigRune installation**. RigRune now reads up to 256 MB, compresses what it sends over SSH, and only gives up on a slow connection when nothing arrives any more. The computer that connects needs this version.
- When a machine doesn't answer, the error says what it reported.
- **Accounts** says **5-hour** and **Weekly** for the limits of Codex. It said **5h** and **7d**, and `rigrune accounts` said **5 hours** and **7 days**.

## 0.1.0-beta.5

Keep a library of thousands of skills: pin, sort and group collections, install large skills and repositories, and sync all of it between computers.

- Pin, sort and group collections. **Pin to top** keeps a collection in its own section of the sidebar. **…** beside **Collections** sorts by name, size, last use or an order that you drag, and **New folder…** puts several collections in one folder that you can also deploy as one. The Deploy page has the same order and folders, and folders stay closed when you restart. In the terminal, use `rigrune collection pin` and `rigrune collection move Rust Python --to Code`. See [Pin, sort and group collections](https://pitchaya-s.github.io/rigrune/library/#pin-sort-and-group-collections).
- Commands accept the short name of a collection in a folder, such as `Rust` for `Code/Rust`. A collection keeps its color when you move it.
- Keep instructions with your skills and agents. RigRune lists the Markdown files in the `instructions/` folder of a source, and deploys them under the name each harness reads, such as `CLAUDE.md` or `AGENTS.md`. See [Share instructions between harnesses](https://pitchaya-s.github.io/rigrune/deploy/#share-instructions-between-harnesses).
- **Usage & accounts → Context** and `rigrune context` count what the plugins of Claude Code add to each session. One plugin with 40 skills can add over 4,000 tokens, and RigRune left them out before.
- [Sync](https://pitchaya-s.github.io/rigrune/sync/) works with large libraries. After a first sync of over 128 MB, every later one stopped with **The files in this repository are too large to sync**. With 17,000 resources, the first review now takes 14 seconds and 0.6 GB of memory, not a minute and 4.7 GB, and later ones take 5 seconds.
- Sync sends skills that it used to keep back: ones with the same name from different repositories, ones with large files or more than 512 files, and unchanged ones from public repositories whose examples look like a secret.
- Skills from GitHub keep their source when they sync, so you can update them on every computer.
- Skills with a hidden file such as `.gitignore` install, without that file. RigRune used to stop with **Selected skill contains a link or unsafe file**. It now also takes settings and test files such as `example.env`, and copies what a link leads to when that is in the same repository, as in the [DBOS skills](https://github.com/dbos-inc/agent-skills). Skills that are a whole repository install too, such as [humanizer](https://github.com/blader/humanizer).
- Large skills install, such as [archify](https://github.com/tt-a1i/archify), [ppt-master](https://github.com/hugohe3/ppt-master) and [taste-skill](https://github.com/leonxlnx/taste-skill). RigRune used to stop with **Missing, linked or oversized file**, **Too many skill files** or **Selection exceeds 64 MiB**. The limit is now 32 MB for a file, and 256 MB and 16,384 files for the skill.
- A skill comes with the skills inside its own folder, which it may open. RigRune left them out before.
- A skill in a folder that is just called `skill` or `skills` takes the name of the plugin or repository, such as [better-icons](https://github.com/better-auth/better-icons). RigRune called it **skills** before. Those in your library keep their name.
- Skills, agents and commands install from large repositories, such as [scientific-agent-skills](https://github.com/K-Dense-AI/scientific-agent-skills). RigRune downloads only the files you chose. It used to stop with **Download exceeds the 33554432 byte limit** or **Incomplete archive**.
- A plugin's hook comes with all the scripts it needs. RigRune left out scripts over 256 KB, those beside a script in the plugin's own folder, and all of them when the command said `${CLAUDE_PLUGIN_ROOT:-.}` or found the folder itself, as in [ponytail](https://github.com/DietrichGebert/ponytail). The hook then failed each time it ran. **If you installed such a hook, install it again.**
- Large libraries respond faster. With 7,600 resources in 430 collections, opening a collection takes 40 ms and not a second. With 17,000 resources, **Go to…** opens in 0.2 seconds and not 1.7.
- Packs with many files install faster. One with 100 skills takes 5 seconds and not 12.
- `rigrune imports` shows the name of each MCP server. It said **nothing** before.
- A long description ends after a whole word with **…** in the details of a skill. It used to stop in the middle of a word.
- `rigrune run codex --with Review -p "PROMPT"` answers when another agent calls it. Codex waited forever for the end of a pipe that the agent kept open. What you pipe in still reaches the harness.
- `rigrune collection create` also takes the icon and the resources, as in `rigrune collection create Frontend review --icon palette`. That is one command and not three, which counts when a script fills a large library.
- `rigrune collection icon` takes the names on [lucide.dev](https://lucide.dev/icons/), such as `lucide:cloud`, and the older names that Lucide replaced, such as `lucide:accessibility`. Some of them showed as a folder.
- An MCP server that you add with `rigrune install-mcp` shows the site it is from. It said **From MCP registry** before.
- `rigrune mcp doctor` says that a remote server has nothing to start. It used to say that only local servers can be shared.

## 0.1.0-beta.4

Search and resume your past sessions, see what a skill can do before you install it and which harnesses open it, and let one agent start another with a collection of its own.

- Search the sessions of all ten harnesses in one place, read them, and press **Resume** to continue one in its harness. Open the new **Sessions** page, or run `rigrune sessions login redirect`. RigRune keeps a copy of the messages on your computer for this, without passwords, keys and tokens. **Search sessions** in **Settings → Privacy** turns it off and deletes the copy. See [Sessions](https://pitchaya-s.github.io/rigrune/sessions/).
- Test which harnesses open a skill. Write a few prompts, and RigRune starts each harness with them in an empty folder where it can only read, and shows where the skill opened. Choose **Test with prompts…** in the menu of a skill, or run `rigrune test pdf-forms "Fill in this form"`. The sessions use your quota, so RigRune says how many there are first. Codex 0.176 and later chooses skills by name only, and the result says so when a skill stays closed there. See [Test a skill](https://pitchaya-s.github.io/rigrune/skill-test/).
- Set up a project in one step. When it has an `apm.yml`, the project file of Microsoft's Agent Package Manager, RigRune installs the skills, agents, commands and MCP servers it names, at the exact commits, and deploys them to that project. It also writes the file from a collection, so others get the same with RigRune or APM. Open **Discover → Project setup**, choose **Save to a project…** in the menu of a collection, or run `rigrune project install` and `rigrune project save Frontend`. See [Set up a project](https://pitchaya-s.github.io/rigrune/projects/).
- Start a harness with a collection that it has for one run, as with `rigrune run codex --with Research`. Nothing is deployed, and the harness keeps your settings and sign-in. Add `-p "PROMPT"` to get an answer and exit, which also lets one agent use another as a subagent. It works with all ten harnesses. See [Runs and subagents](https://pitchaya-s.github.io/rigrune/run/).
- `rigrune teach` deploys a skill about RigRune to your agents, so they can find, install and deploy resources for you and hand work to another harness. The permissions of each harness decide what an agent may do without asking. In the app, open **Settings → Agents**.
- Save what is deployed in Home as a **profile**, and switch between profiles with one review and one undo. Use the menu in **Deploy & sync**, or `rigrune profile save Frontend` and `rigrune profile Frontend`. Projects keep what they have.
- Clean up skills that load in harnesses that don't use them. RigRune moves them out of folders that many harnesses read, such as `~/.agents/skills`, and deploys each one only where you used it in the last 30 days, with one review and one undo. Open **Unused** and select **Clean up skills…**, or run `rigrune cleanup`.
- See what a skill, agent, command, hook or collection can do before you install it: code it downloads and runs, places with keys it names, invisible text, commands that run on their own, web addresses and scripts. Choose a line to read it in its file. An update lists only what it adds. `rigrune install` shows the list and asks first in a terminal. The rules run on your computer and can miss things, so read the files too. See [What this can do](https://pitchaya-s.github.io/rigrune/discover/#what-this-can-do).
- See which commands your agents ran in the last 30 days, how often and in which harness, with the risky ones without a rule first. **Block** or **Ask first** next to a command makes the rule. Open **Deploy & sync → Permissions**, or run `rigrune permissions ran`. RigRune reads the session logs on your computer and saves nothing.
- Undo works after a harness or another program has written to the same settings file. RigRune takes back its own entries and keeps theirs. It used to stop with **Restore blocked**. This applies to changes you make from this version on.
- Commands that only read, such as `rigrune list`, work in a read-only sandbox like the one of Codex. They used to fail there.
- `rigrune accounts` shows limits as **5 hours**, **9.0% used** and **resets in 4 hours**, not as minutes and a UTC time.
- Adding an MCP server says when its package has no fixed version, because a new release can then change what runs.
- One review can remove a collection and deploy another that has the same skill, agent or MCP server. RigRune used to stop at the file they share.
- On another machine, the commands that RigRune suggests name it, as in `rigrune --ssh staging undo`.
- Grok runs hooks whose command uses shell variables. It skipped them when it didn't know the variable. **If you deployed such a hook to Grok, run `rigrune deploy --update`.**

## 0.1.0-beta.3

Read and correct what Claude Code remembers, see when any of the ten harnesses last used something, and get important fixes for hooks and blocked commands.

- Read, correct and delete the notes that Claude Code keeps for itself, from every project in one place. Open the new **Memory** page, or run `rigrune memory`. A note and its line in `MEMORY.md` change together, and you can undo it. RigRune says when an index is longer than what Claude Code reads.
- Turn a note into an instruction for all your harnesses with **Add to instructions**, or `rigrune memory use NOTE`. RigRune writes as few files as it can and names every harness that reads each one.
- Sync those notes between computers through your Git repository. This is off until you choose it. A note goes only to computers that have its project, and one with a secret in it stays where it is.
- **Last used** covers all ten harnesses. It now also reads the session logs of Antigravity, Cursor, GitHub Copilot, Grok and Kiro, and finds agents in Codex and Gemini CLI, MCP servers and commands in Gemini CLI, sessions that run as one of your agents, and skills you start by typing their name.
- **Last used** is right for Codex in sessions that last several days, and for skills that Codex opens in a loop or through another program. Some of them were shown as unused. Days now change at midnight in your time zone.
- **Estimated cost** includes what writing to the cache costs, which it counted as ordinary input. Estimates for Claude Code go up. The list has prices for Claude Opus 5.6, Sonnet 5.6 and other new models, and `rigrune usage` no longer shows a model without a price as free.
- **Context** and **Unused** leave out skills that you turned off in Codex or Claude Code, or that only you can start. The setting for that, `disable-model-invocation`, also counts in Antigravity, Cursor, GitHub Copilot and Grok. A skill in two folders counts once, except in Codex, which lists both.
- Filtering by GitHub Copilot finds its MCP servers too. They were listed under a second name, Copilot CLI.
- RigRune follows a harness folder that you moved, as with `CLAUDE_CONFIG_DIR` or `CODEX_HOME`, everywhere. You choose it in **Settings → Home directories** or with `rigrune root`. Usage, **Last used**, import settings and blocked commands still used the folder in Home before. **If you blocked commands on such a computer, block them again**, because the rule went into a file that the harness doesn't read.
- Only the harness itself finds a folder that was moved like that. RigRune used to skip Cursor, Grok, OpenCode and Kilo Code with **Already read**. It also reads Claude Code's MCP servers from the `.claude.json` in that folder.
- A scan notice says when one of those settings leads to a folder RigRune doesn't read.
- Hooks with a backslash or a line break in their command deploy correctly to Claude Code, Codex, Gemini CLI and Antigravity. RigRune used to refuse them, write another command, or leave the settings file unreadable for the harness. **If you deployed such a hook, look for Update available in Deploy & sync, or run `rigrune deploy --update`.** The update replaces what was wrong.
- Deploying a skill to one harness no longer takes it away from OpenCode and Kilo Code when they had it already, in their own folder or in `.agents/skills`.
- A skill you keep in `~/.agents/skills` gets no link in the folders of harnesses that read it there. Deployments that have such links show an update that removes them.
- `rigrune deploy --update` also removes second copies of a skill, as the app does. It used to say that everything was up to date.

## 0.1.0-beta.2

Block risky commands in every harness at once, and keep your collections the same on several computers through Git.

- Keep your collections the same on several computers, or across a team, through a Git repository. Connect a private one in **Deploy & sync → Git** or with `rigrune sync connect OWNER/NAME`, then sync when you want. You review what comes in and what goes out, choose between versions when both sides changed one, and can undo it. Resources that seem to have a secret in them stay on your computer.
- Block a command such as `git push --force` in all your harnesses at once, or have them ask first. Open **Deploy & sync → Permissions**, or run `rigrune permissions block "git push --force"`. RigRune writes the rule the way each harness needs it, shows the rules you already have, and says when another one would decide instead.
- Deploy skills, agents and commands into harness folders that are links, as dotfiles managers make them. They go into the folder the link leads to, and the review names that folder and its Git repository. RigRune used to stop at such a folder. Links in a project are followed only when they stay inside it.
- Harnesses whose skill folders lead to the same place share one copy, which stays until you remove it from each of them.
- `rigrune list` says what the scan skipped even when nothing matches, such as a linked skills folder you haven't trusted yet.
- A review counts only its changes. It used to count notices too.
- RigRune has a new icon that stands out on light and dark backgrounds. A Cargo install updates it in the application menu the next time you open RigRune.
- `cargo binstall rigrune` downloads the command line build for x86-64 Linux, so there is nothing to compile.
- On a Mac, `rigrune` opens its window and gives the terminal back. The window used to close with the terminal.
- Delete buttons are easy to read in the dark theme, and deleting a collection only mentions deployments when it has some.

## 0.1.0-beta.1

The first beta. The command line shows each change in plain words before it applies it, secrets stay out of what you share, and Discover installs any part of a Claude Code plugin for any harness.

### Command line

- `rigrune deploy Frontend codex claude` shows the changes in words, asks about versions that differ, and applies them once you agree. It used to print JSON with a token to paste into a second command. Resources go by name instead of a long ID. `collections`, `deployments`, `history`, `machines`, `mcp list` and `search` print tables, and `rigrune --help` groups commands by task.
- `rigrune undo` takes back the latest change, and `rigrune deploy --update` reviews every waiting update at once. `switch`, `assignments` and `restore` still work, and scripts still get JSON from a pipe or with `--json`. Add `--yes` to apply without a question.
- Press Tab to complete commands and the names of your collections, resources, projects and harnesses. `rigrune completions` prints the script for bash, zsh, fish or elvish.
- `rigrune settings` lists every setting with its value and choices, and takes `on` and `off`. Every command explains each of its arguments in `--help`.
- `rigrune collections Frontend` lists what is in a collection.
- `rigrune list` ends with what the scan skipped and why.
- `rigrune external` says so when no app opens the file.

### Secrets and sharing

- Secrets stay out of what you see and share. RigRune takes passwords, keys and tokens out of a server's error output, and out of a collection when you share it. It lists what it took out, and you can put it back. Turn this off with **Hide secrets** in the new **Settings → Privacy**, which now also has **Show private files**.
- Sharing a collection stops at an MCP server whose address was made for one person, as Zapier's are. Anyone with that address could use the server.
- A shared collection can hold a skill that several harnesses have the same copy of. **Share** used to stop with **Duplicate skill name**.
- **Share** asks which machine to send a collection to. It used to offer the one it came from first.

### Deployments

- Settings files that are links, as dotfiles managers make them, work like any other. RigRune shows their MCP servers and hooks, edits the file a link leads to, and names that file and its Git repository in every review. It used to skip them. Links in a project are followed only when they stay inside it.
- Deploy into a repository your team shares. **Copy into projects** in **Settings → Deployment** puts copies into projects and keeps live links at home. Without it, the review warns that links into a Git repository only work on your machine.
- Links between two folders of the same project are relative, so they still work in another checkout.
- Removing a deployment leaves a harness as it was. A skill, agent or MCP server that the deployment replaced comes back, and empty folders go away. It used to come back only if you undid the deployment in **History**. This also works for what alpha.5 deployed.
- When you remove the last deployment on a machine, Grok and GitHub Copilot read other harnesses' folders again. RigRune used to leave those imports off.
- **Remove all** in the **List** view clears a project or Home in one review.
- When a project was deleted or moved, you can remove its deployments and then the project. RigRune stopped with **No such file or directory**, which left both stuck. The grid marks the project instead of offering updates for it.
- When a collection holds two identical copies of a resource, the review files that under notes. It used to look like something was left out.
- RigRune stays quick after many deployments. Every action read the whole undo history in small pieces, so a scan could take seconds. **History** keeps the last 100 changes.

### MCP servers

- Deploy MCP servers that read an API key from an environment variable. RigRune writes a reference such as `${GITHUB_TOKEN}` the way each harness reads it, in `env`, `headers` and `args`. These servers used to be left out, and a reference in `args` was copied as plain text to harnesses that can't fill it in.
- Add, share and compare those servers too. **New → MCP server** keeps a header such as `Authorization: Bearer ${GITHUB_TOKEN}`. When you paste one with the key in it, RigRune leaves the key out and asks which variable holds it. A shared collection can include these servers, and the deploy review says which variable goes to which site.
- Deploy and add remote MCP servers with options in their address, such as `?read_only=true`. They were refused along with addresses that hold a key. When an address can't be used, the message says why. A note such as `description` in a server's settings no longer keeps it from other harnesses.
- Servers added with `claude mcp add` or Copilot CLI deploy to other harnesses. Their empty `env` or `tools` setting used to leave them out. If a server was left out of a deployment for this reason, open the deployment and select it under **Include**.
- **Test connection** fills in the environment variables a server refers to, or says which one is missing. It used to pass `${NAME}` as the value, so a working server could fail. **MCP servers** lists the variables each server needs.
- When an MCP server fails its test, RigRune shows what the server wrote, says whether it stopped, with its exit code, or wrote logs where its answers belong. All of this used to read as a closed connection. A project's server starts in its project instead of your home folder.
- After you move RigRune, for example from a Cargo install to a package, **Deploy & sync** offers an update for the shared MCP servers that still start the old program. They used to stop working without a word.
- MCP servers in a Claude Code plugin folder show up when its `.mcp.json` lists them without `mcpServers`, as many plugins do. A server that starts from `${CLAUDE_PLUGIN_ROOT}` works in every harness, because RigRune writes the folder's path.
- MCP servers deploy to OpenCode and Kilo Code when you have both a `.json` and a `.jsonc` settings file. They read both, and RigRune asked you to merge them first.
- Deploy MCP servers and hooks into a settings file that's still empty. When a file can't be read, the message names the line to fix.

### Discover and library

- **Discover** searches four more sources: the Claude Code plugins in Anthropic's two marketplaces, Awesome Copilot, GitHub's MCP Registry and Docker's MCP catalog. Open a plugin to choose which of its skills, agents, commands, hooks and MCP servers to install, for any harness. In the terminal, use `rigrune search review --source plugins` and `rigrune install OWNER/REPO --plugin FOLDER`.
- Hooks from a plugin come with the scripts they run. RigRune used to install only the hook's settings, so each run failed.
- **Discover** shows **Set up** for remote MCP servers that need a key, with the publisher's note on where to get one. It used to install only the address, and the server refused to connect.
- Dotfiles work without retyping paths. When a harness folder, or a skill, agent or command in it, links to a folder RigRune doesn't read yet, **Scan notices** offers **Add folder** for the folder that holds them. Linked agents and commands used to be left out without a notice, and never showed which harnesses read them.
- A resource folder can keep its skills in `skills/`, next to `agents/` and `commands/`. Adding a Claude Code plugin or a dotfiles folder used to find only its agents and commands.
- Scripts inside a skill stay runnable when you install the skill, copy it to another machine or add it to your library. RigRune only did this for hooks, so a skill that ran its own script could fail with **Permission denied**.
- Monorepo packages are easy to add. RigRune finds folders inside your projects that have their own skills, agents, commands or MCP servers, and **Settings → Projects** adds one or all of them. In the terminal, a project goes by name, as in `--project web`, and `rigrune path` takes several folders.
- Agents and commands go by name, `reviewer` instead of `reviewer.md`, in the app and in the terminal.

### Machines, usage and settings

- RigRune builds on macOS, and its tests pass there. There are no Mac packages yet, and saved sign-ins of Claude Code and Antigravity can't be switched on a Mac.
- **Compare** works with a machine on an older RigRune. It compares skills and MCP servers, and says what it leaves out.
- When another machine runs an older RigRune that can't do something, the error says so and names the command that updates it. It used to blame the connection.
- Work in Git worktrees and subfolders counts toward its repository in **Usage**. Each one used to show as a project of its own. A project skill you use in a worktree has a **Last used** date, and Gemini CLI sessions show their project instead of a code. RigRune suggests a repository once when you add projects.
- RigRune leaves upgrades of a harness you installed with Homebrew to Homebrew.
- **Settings → About** links to the documentation, the release notes and the form for reporting a problem.
- The title of a **Settings** page stays in place while you scroll.

## 0.1.0-alpha.5

### Deployments

- Deploy over copies that are already there. Identical ones are replaced for you, with a backup. When a version differs, the review shows the differences and you choose **Keep existing** or **Replace**. The rest of the collection deploys either way. MCP servers with the same name work the same way. The CLI takes `--keep` and `--replace`.
- Deploy `CLAUDE.md`, `AGENTS.md` and other instruction files. Each harness gets the file under the name it reads, and harnesses that already read the original get no second copy.
- Deploy straight from the library. Select resources, choose **Deploy**, then pick a collection, harness and place.
- Add projects from a list of folders where you have used Claude Code or Codex.
- Resources that a harness can't take are listed as **Left out** instead of blocking the rest of the collection.
- Deployments survive changes made outside RigRune. Codex, Gemini CLI and other harnesses can rewrite their settings without blocking an update or removal. An edited copy, translation or MCP server can be kept or replaced, a deleted one is added again, and removing a deployment leaves edited files in place. The grid shows **Update available** when something changed.
- Update what you installed from GitHub while it's deployed. RigRune refused before, so you had to remove every deployment first. The new version goes to the library, and each deployment offers it as an update.
- **Review updates** in the grid goes through every waiting update in one review. The sidebar counts them.
- Agents, commands, hooks and MCP servers show **Update available** when their source changes. Only copied skills did before.
- The review puts what needs attention first and folds what stays the same. Applying it returns to the grid, and **History** names the change, as in **Update Review for Codex and Kiro in Home**.
- Update a deployment after an MCP server's source changes, or after a source is deleted.
- Rename or move a collection while it's deployed. Deployments and restore points follow.
- The grid marks collections a harness already reads where they are as **Already there**.
- Read-only folders are found during the review instead of partway through applying it.
- MCP entries follow the indentation of the file they're added to.
- Files with SELinux labels, as on Fedora, are no longer refused.
- Merging a package reuses an identical resource even when another one has the same name.
- **Compare** shows what differs between two machines in one step, now with agents, commands and hooks. Copy several missing resources at once, or replace a skill, agent or command that differs and undo it in **History**. Resources that share a name are matched by where they are instead of being skipped as **Duplicate name**.

### Library and usage

- Testing an MCP server that quits right away says to check its command instead of showing **Broken pipe**.
- Usage from current Gemini CLI sessions and OpenCode 2 is counted. RigRune only read their older formats, so newer sessions were missing.
- Switching accounts twice in quick succession no longer reports **Another account switch is in progress** when the first one has finished.
- Create a skill, agent or command with **New** in the library, then write it in the editor. The CLI has `rigrune create`.
- Add an MCP server by pasting its command, URL, config or `claude mcp add` line. Choose **New**, then **MCP server**. Values such as API keys stay in a private file, and harness settings only get a connection to the server. The CLI has `rigrune mcp add`.
- **Set up** in Discover adds MCP Registry servers that run on your computer, and asks for the variables their publisher lists. Discover listed them without a way to install them.
- Delete an MCP server from its details, and see the command or address it uses there.
- Make two copies of a skill, agent or command match. Compare them under **Similar names** and choose **Replace**.
- **Test connection** waits 30 seconds instead of 10, so a package has time to download.
- Install something again after deleting it. RigRune refused because the folder it had been in still existed.
- See what you use. **Last used** in the library shows when a harness last used a skill, agent, command or MCP server, and **Unused** lists what loads in every session without a recorded use in 30 days.
- **Usage & accounts → Context** estimates the tokens each harness loads at the start of a session, in Home or in a project, and what they come from. The CLI has `rigrune context`.
- **Test connection** estimates the size of an MCP server's tool definitions.
- Searching no longer matches the path to your home directory. A search or saved filter that contained part of your user name used to match everything, including in collections built from filters.
- Share resources with **Copy**. The dialog showed text to select by hand, and offered to save a copy to the same computer.
- **Discover → Updates** checks everything you installed from GitHub at once and shows the lines that change before you update. The CLI has `rigrune imports --check` and `rigrune browse --source`.
- Imported resources show where they came from, as in **From anthropics/skills**, instead of a path with a long digest.
- **Import JSON** says when the pasted text is incomplete.
- Suggested tags leave out ones a resource already has.
- **History** names what changed, as in **Deploy Frontend to Codex in Home**, and says when in plain dates.
- Descriptions written over several lines, as in `description: >`, are read in full. Agents, commands and rules show their own description.

### Interface

- A quieter look. Lists use thin lines, one type scale and fewer boxes, badges and accent colors, so the names and paths stand out.
- The library table has a **Type** column you can sort by, and counts sit beside the page name.
- **Deploy & sync** gathers its view options in one **Display** menu, and staged changes read as sentences.
- Discover opens as a list with a description, type and install count for each result. Cards are one click away.
- Dialogs name what they act on and end with the same buttons in the same place.
- The editor uses the app's own colors in both themes and with every accent.
- At narrow widths, the library keeps its title, search and bulk actions on one line.
- Press **Ctrl+K** or choose **Go to…** to jump to any resource, collection, page or machine. **Ctrl+F** searches the current page.
- **MCP servers** shows which harnesses read each server. Clients, memory and status appear once a server is shared.
- **Edit file** and **Edit config** replace **Inspect file** and **Inspect config**, which opened an editor.
- The usage chart has round numbers on its axis and dates such as Dec 17.
- Files whose names start with a dot sort by their first letter, so `.mcp.json` no longer starts the library.
- The editor highlights the frontmatter in skills, agents and commands instead of showing it as a heading.
- **Compare** offers **Add machine** when there is nothing to compare with.
- **Similar names** says whether copies are **Identical** or **Different** and shows the lines that differ.
- An empty library, **Deploy & sync** and **MCP servers** page point to **Add folder** and Discover.
- The library rescans this computer when you return to the window.
- **Settings → About** shows the installed version and checks for a newer one when you ask.
- Harness names appear above the deployment grid. The staged changes bar appears only when something is staged.
- **Esc** closes the usage calendar after paging to the oldest month, and leaving Settings no longer takes focus from a field you have already clicked.
- Clearer wording throughout. Collections are deployed, updated and removed, where earlier versions also said activated, assigned, disabled and retired.

## 0.1.0-alpha.4

### Deployments

- Select a row label to stage activation for all visible harnesses at that location. Active assignments stay enabled. Review changes by harness, collection and location before applying.
- Deploy MCP servers to Claude Code at Home in `~/.claude.json` or in a project's `.mcp.json`. Changes to unrelated account and project settings no longer prevent removal of a managed server.
- Skip unsupported hooks while installing the rest of a collection. The review identifies the skipped hooks and explains why.
- Select Grok independently of Claude Code and Cursor when isolation is on. Explicitly enabling Grok isolation applies the settings immediately.

### Library and Discover

- Install resources without automatically creating an Imported collection. Choose a collection from the Install menu or organize resources later. Existing collections and import history are preserved.
- Open an active collection's deployment controls from **Activated**. The resource details pane groups assigned harnesses by collection and destination.
- The desktop and CLI share a new default harness order. Custom orders are preserved.

## 0.1.0-alpha.3

### Resources

- Delete a resource from its details pane or context menu, or select several and choose **Delete**. Undo restores files, entries and collection labels in one step. **Settings → Interface → Confirm resource deletion** brings back prompts after **Never show again**.
- Delete a local hook alongside a deployed MCP server without disrupting the server. When a deployment protects a whole file, the message identifies the deployment and shows the error only once.
- Collapse Library and Collections independently. Resource details and editors use the full height of the window. **Inspect config** opens individual entries and shared MCP configs.

- Potential readers, reader filters and Settings folder readers now follow Deployment isolation. Skills that OpenCode or Kilo Code hide by name no longer list them as readers.
- Read private account files such as `~/.claude.json` in the built-in editor after turning on **Settings → Editor → Show private files**, or with `rigrune inspect --private`. They open read-only.
- MCP details combine sharing, deployments and diagnostics in one pane. Unlink individual entries without affecting the others.

### Deployment and configuration

- OpenCode 2 support. RigRune finds MCP servers under `mcp.servers`, adds new ones there, and no longer lists the `servers` and `timeout` tables as servers. The OpenCode **Deployment isolation** switch now writes `opencode.jsonc`, because OpenCode 2 ignores `config.json`. The next deployment moves existing rules. Potential readers also follow OpenCode 2 `permissions` rules and the `skill` and `~/.opencode/skills` folders.
- MCP servers and hooks open on **This entry**, which shows only their own part of a config file. Edit an MCP entry there, including in `~/.claude.json`, and saving leaves the rest of the file and its comments as they were. Choose **Whole file** for everything else. The CLI takes `--entry`.
- Share any local MCP server, including commands given as paths and entries with environment variables, working folders or timeouts. RigRune builds one shared config from the chosen entry and its matches and lists differences by variable name. Edit it with **Inspect config** or `rigrune mcp config`. Each config lives in a private file in RigRune's data folder, so values such as API keys stay out of library state and History. Each harness entry keeps its own settings, such as timeouts, next to the shared connection.
- **Deployment isolation** switches start on. Grok can also skip Claude and Cursor hooks, MCP entries and other supported imports. A deployment that would let GitHub Copilot, Grok, OpenCode or Kilo Code read skills meant for another harness keeps them apart in the same review. Flipping a switch applies it at once, and deployments remember when you turn one off.
- When a server can't be copied to another harness, the reason names the setting that blocks it, such as `timeout`, or the full command path.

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
