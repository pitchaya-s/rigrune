# Deploy and recover

An **assignment** connects a collection to a harness at one destination. The destination can be the user's home or a registered project on a particular machine.

## Choose links or copies

Open **Settings → Deployment** on the destination machine. The choice affects future skill deployments.

| Method | Behavior | Choose it when |
| --- | --- | --- |
| Live link | The target points at the source. Source edits are visible immediately. | You maintain one skill for several tools. |
| Copy | The target gets an independent snapshot. Refresh to distribute edits. | You want to review changes before a project receives them. |

The CLI equivalents are `rigrune deployment link` and `rigrune deployment copy`.

## Review a project deployment

1. Register the repository in **Settings → Projects**.
2. Open **Deploy & sync → Deploy**. Select the machine and project.
3. Select the cell where the collection meets the harness. Select more cells if needed.
4. Choose **Review**. Check paths, possible readers, exclusions and blocked changes for each machine.
5. Apply the reviewed changes and check each machine’s result. A failure on one machine leaves successful changes on the others in place.

![Deployment grid with Review demo staged for Codex at Home](assets/deploy-light.png#only-light){ .preview loading=lazy }
![Deployment grid with Review demo staged for Codex at Home](assets/deploy-dark.png#only-dark){ .preview loading=lazy }

The purple cell is a staged change. **Clear all** discards the selection before review. To target a repository instead of Home, select its project destination first.

For example, preview giving Claude Code the **Frontend** collection in the **shop** project for an hour.

```bash
rigrune switch Frontend --harness claude --project "$HOME/work/shop" --minutes 60
```

Repeat with `--apply REVIEW_TOKEN` using the returned `review` value. The desktop app or `rigrune expire` must process expired assignments. A time limit alone cannot remove files while neither is running.

!!! warning "An existing file blocks the change"
    Inspect both versions before proceeding. The `--adopt` option moves existing target skills into managed storage and creates live links. Review the proposed moves before applying.

## Refresh an assignment

After changing collection membership or a copied skill, check current assignments. Use the same project and harness as the original deployment.

```bash
rigrune assignments
rigrune switch Frontend --harness claude --project "$HOME/work/shop" --refresh
```

Use `--exclude RESOURCE_ID` to omit an item. Refresh keeps saved exclusions unless you pass `--reset-exclusions`. To remove an assignment, replace `--refresh` with `--disable`. Review and apply each operation separately.

## Recover after an interruption

If a connection drops, the machine may already have applied the change. In **Deploy & sync → Machines**, use **Check outcome** before retrying. The CLI equivalent is `rigrune outcome REVIEW_TOKEN` on that machine.

For a completed operation, open **History** and inspect the latest restore point. Run `rigrune history` and check the title and affected paths. Only use `rigrune restore HISTORY_ID` if you intend to restore that operation. A history ID and a preview token serve different purposes.
