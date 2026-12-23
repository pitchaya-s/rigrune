# Your first deployment

This exercise creates a skill called `review-notes` and previews where Codex would read it. You can stop before applying. Use a fresh directory and a collection name that you haven't used before.

## 1. Write a skill

Run this in a Linux shell. The final command writes a new file inside a temporary directory under your home folder. Keep this shell open for the following steps.

```bash
demo=$(mktemp -d "$HOME/rigrune-demo.XXXXXX")
mkdir "$demo/review-notes"
cat > "$demo/review-notes/SKILL.md" <<'SKILL'
---
name: review-notes
description: Summarize code review findings before a handoff.
---
List each finding with its file, impact and proposed fix.
End with any open questions.
SKILL
echo "$demo"
```

## 2. Add it to a collection

=== "Desktop"

    1. Go to **Settings → Resource folders** and add the directory printed above.
    2. Return to **All resources** and find **review-notes**. Press **F5** if needed.
    3. Use the **+** next to **Collections** to create **Review demo**.
    4. Drag **review-notes** onto **Review demo**. Open the collection and confirm the skill appears.

=== "CLI"

    ```bash
    rigrune path source "$demo"
    rigrune collection create "Review demo"
    rigrune collection add "Review demo" "$demo/review-notes"
    rigrune list --group "Review demo"
    ```

    The last command should print one skill. Its ID is the full directory path.

## 3. Preview the change

=== "Desktop"

    Open **Deploy & sync**. In the **Review demo** row, select the **Codex** cell at **Home**, then choose **Review 1 destination**. Selecting the row label stages every visible harness. Stop before confirming to leave the target unchanged.

=== "CLI"

    ```bash
    rigrune switch "Review demo" --harness codex
    ```

    Read `changes`, check that `blocked` is empty and keep the `review` value. This command only previews the deployment.

Look for the destination path and the list of possible readers. If the destination is a folder other harnesses also read, such as `.claude/skills`, they may pick up the skill too. See [Skills in shared folders](deploy.md#skills-in-shared-folders).

![Review changes screen showing the proposed live link for review-notes and its possible readers](assets/quickstart-light.png#only-light){ .preview loading=lazy }
![Review changes screen showing the proposed live link for review-notes and its possible readers](assets/quickstart-dark.png#only-dark){ .preview loading=lazy }

This example uses a temporary home directory. Your paths will differ. The preview shows one destination and several possible readers. Check that the link points back to your demo folder. Choose **Back to selection** if the path or scope is wrong.

## 4. Apply and undo (optional)

Choose **Apply changes** in the desktop app, or replace `REVIEW_TOKEN` with the value you just received.

```bash
rigrune switch "Review demo" --harness codex --apply REVIEW_TOKEN
rigrune assignments
```

To remove the deployment, select its cell in **Deploy & sync**, choose **Review 1 destination**, then **Apply changes**. From the command line, preview the same change first. Use the **new** review token for the second command.

```bash
rigrune switch "Review demo" --harness codex --disable
rigrune switch "Review demo" --harness codex --disable --apply NEW_TOKEN
```

Once nothing deploys the demo, you can remove **Review demo** and its source folder registration. The original skill stays on disk.

```bash
rigrune collection delete "Review demo"
rigrune path source "$demo" --remove
```
