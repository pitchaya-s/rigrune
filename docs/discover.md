# Discover and install

Open **Discover** to search for individual skills or MCP servers. Choose **Install** on a result to select a collection directly, or open the result to review its contents first.

## Pick search sources

In **Settings → Workspace → Discover search sources**, enable the directories you want RigRune to query.

| Directory | Content | CLI selector |
| --- | --- | --- |
| skills.sh | GitHub skills | `skills.sh` |
| SkillsMP | Indexed skill folders | `skillsmp` |
| AgentSkills.in | Agent Skills directory | `agentskills` |
| MCP Registry | Public MCP servers | `mcp` |

```bash
rigrune search frontend --hide-owned
rigrune search frontend --source skillsmp --page 2
rigrune search documentation --mcp
rigrune recommend
```

![Discover showing six sample results for frontend with Install buttons](assets/discover-light.png#only-light){ .preview loading=lazy }
![Discover showing six sample results for frontend with Install buttons](assets/discover-dark.png#only-dark){ .preview loading=lazy }

Type a query and choose **Search online**. To restrict the results, select **Skills** or **MCP servers**. The result names and counts here are examples.

Search results depend on enabled sources, their indexing and pagination. Duplicate matches and **Hide items in library** can reduce the total. Turn off that option to find skills that share a name with something you already have.

Recommendations use broad topics derived from your library, including names, tags, collections and skill descriptions. The CLI gives favorites more weight and searches enabled directories for relevant items.

## Review a repository

1. Open a skill and read its `SKILL.md`. Inspect scripts and instructions that could change files or contact a service.
2. Check **From the same repo** for sibling skills. Expand the section for the full list. **Similar skills** helps find alternatives from other repositories.
3. Choose **Install** and select the collection. Open it in the library to check the new resource.

Set **Related skills per section** in **Settings → Workspace** to change both preview lengths. The default is six.

For a repository with several skills, browse first. Replace `OWNER/REPO` and `skills/example` with the repository and one returned folder.

```bash
rigrune browse OWNER/REPO
rigrune browse OWNER/REPO --path skills/example
rigrune install OWNER/REPO --path skills/example --group Frontend
rigrune imports
```

Use the same `--revision` on browse and install to select a specific commit. Omitting `--group` uses **Imported**.

Browsing and installing call the GitHub API. Sign in with `gh auth login` or set `GH_TOKEN` first, or GitHub stops answering after 60 requests an hour. See [Connect GitHub](install.md#connect-github-recommended).

## Add an MCP server

Check who operates the endpoint and what project data the server will receive. Replace the example URL with the provider's HTTPS endpoint.

```bash
rigrune install-mcp docs https://example.org/mcp --group Frontend
```

Installing adds the resource to your library. [Deploy the collection](deploy.md) to make it available to a harness.
