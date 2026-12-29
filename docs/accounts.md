# Accounts and sign-in

Go to **Usage → All accounts**. The list groups matching identities, and the sidebar opens a single account. **Active in** shows which harnesses currently use that identity. Edit the label to give an account a local nickname. This leaves the provider's account name unchanged.

```bash
rigrune accounts --identities
rigrune accounts --all-machines --identities
rigrune account status codex
```

**Usage → Harnesses** shows individual installations, configured providers and actions. Select one machine before changing a sign-in.

![Example accounts with Active in badges, a saved sign-in and a five-hour quota](assets/accounts-light.png#only-light){ .preview loading=lazy }
![Example accounts with Active in badges, a saved sign-in and a five-hour quota](assets/accounts-dark.png#only-dark){ .preview loading=lazy }

In this example, the same OpenAI identity is active in two harnesses. The second OpenAI entry is a saved sign-in. Open **Harnesses** to choose which harness to switch.

## Add an account

Choose **Add account** for the harness you intend to use. To keep the current sign-in so you can switch back to it later, close running sessions and choose **Save and sign in**.

| Harness | How to complete the flow |
| --- | --- |
| Codex, GitHub Copilot, Kiro | Follow the provider link and enter or verify the device code. RigRune polls for completion. |
| Claude Code, Antigravity | Open the link and paste the authorization code into RigRune if prompted. |
| OpenCode, Kilo Code | Choose a provider through the harness's own account manager. A configured provider may expose no email or balance. |

Only approve a sign-in you initiated. Keep the dialog open until the CLI completes.

For example, save the current Codex login and open the next provider approval in a browser.

```bash
rigrune account login codex --save-current --open
```

For terminal-only flows, start `rigrune account login opencode --native` locally. If the desktop app cannot find a terminal, launch it with an installed executable, for example `TERMINAL=kitty rigrune`. Omit terminal flags.

## Switch the default account

1. Close active harness sessions. Under **Usage → Harnesses**, find the intended harness.
2. Choose **Switch to** beside a saved account and confirm the destination.
3. Launch the harness normally. Check the identity in **All accounts**.

```bash
rigrune account switch codex "name@example.org"
rigrune account status codex
```

A shell with a different configuration directory or an IDE with its own authentication can use a different account. Accounts sharing an email can be indistinguishable.

| Entry | What it keeps | How to remove it |
| --- | --- | --- |
| Saved sign-in | A session that can be restored while valid | Switch to it and sign out locally. |
| Remembered account | A name for a future login | **Forget account** removes the name. |

## Where saved sign-ins are kept

Switching works by moving a harness's own login file aside and putting another one in its place. RigRune changes only these files:

| Harness | Files RigRune swaps |
| --- | --- |
| Codex (ChatGPT login) | `~/.codex/auth.json` |
| Claude Code | `~/.claude/.credentials.json` and the account section of `~/.claude.json` |
| Antigravity | Its entry in the desktop keyring, renamed rather than copied |

Inactive sign-ins go into your desktop keyring (GNOME Keyring, KWallet or another Secret Service provider), the same place `gh` and Codex keep tokens. **All accounts** shows *in your keyring* beside each one, for example *Saved Codex sign-in, in your keyring*. RigRune reads the keyring only while it is unlocked and never shows an unlock prompt of its own.

When no keyring is reachable, for example over SSH or on a server without a desktop session, a saved sign-in stays in an owner-only file under `~/.local/share/rigrune/sign-ins` and **All accounts** shows *in a private file* beside it. That file is as sensitive as the harness's own login file. Keep the folder out of backups you share and synced folders. The next time RigRune runs with the keyring unlocked, it moves the file into the keyring and deletes it.

!!! note "Provider terms"
    Saving several sign-ins for one harness is meant for people who own more than one account, such as work and personal. Check your provider's terms before sharing an account.

## Limits and resets

Each account in **All accounts** shows how much of its limits is used, when they reset, and how full they will be by then if you go on as you did since the window started. At the start of a window it is too early to say.

A limit normally refills when its window ends. It can also refill early. OpenAI and Anthropic now and then refill everyone at once, and they give accounts a **saved reset** that you use when you choose, until it expires. The account shows how many you have and when the first one expires. Three days before, RigRune also warns you in **Usage**.

Open **Reset history** under an account to see when its limits refilled, how early, and how much was left unused.

![An account with two saved resets, its limits and its reset history](assets/resets-light.png#only-light){ .preview loading=lazy }
![An account with two saved resets, its limits and its reset history](assets/resets-dark.png#only-dark){ .preview loading=lazy }

```bash
rigrune accounts
rigrune account resets codex
rigrune account resets claude --days 30
```

### Use a saved reset

For Codex, select **Use reset…**, check the account, and confirm. RigRune uses the reset that expires first. It refills the limits of your plan at once, you can't take it back, and your next week starts that day. OpenAI refuses while too much of your limits is left, and then the reset stays saved. See [How resets work in Codex](https://help.openai.com/en/articles/20001498-how-resets-work-in-codex).

```bash
rigrune account use-reset codex
```

If the answer gets lost on the way, try again. The second try counts as the same one, so it can't use a second reset.

If Claude Code reports a saved reset, RigRune shows it too, but can't use it for you. Do that on [claude.ai](https://claude.ai/settings/usage), which also shows the ones that Claude Code doesn't report. See [What is a limit reset?](https://support.claude.com/en/articles/17007452-what-is-a-limit-reset)

### Where the history comes from

Codex writes its limits into the log of every session, so its history goes back as far as your logs do. Other harnesses only tell their limits now, so their history starts when RigRune first reads them and grows each time you open **Usage** or run `rigrune accounts`.

- Codex's logs don't name the account, so what they tell is under the account that is signed in now. If you used another one, its limit can look like an early refill.
- The time is when the new window started. For Codex that is your first message after the refill.
- RigRune can't tell why a limit refilled early, unless it was a saved reset.

The history is in `limits.db` in RigRune's data folder, `~/.local/share/rigrune`. It holds the account name, percentages and times. Delete the file to start over.

## Turn account switching off

Saved account switching is on by default. To stop RigRune from saving and swapping sign-ins on a machine, turn off **Settings → Workspace → Saved account switching**, or run:

```bash
rigrune settings set accounts:switching off
```

Sign-in, sign-out and usage still work. Existing saved sign-ins stay where they are until you forget them. Set `RIGRUNE_KEYRING=0` to keep saved sign-ins in files even when a keyring is available.

## Sign in over SSH

[Register the machine](machines.md) first. The remote harness runs there and stores the sign-in there. Approve the request in your local browser.

```bash
rigrune --ssh lab account login claude --open
rigrune --ssh lab account status claude
```

SSH supports guided browser login, saved account switching and recovery. Terminal flows and sign-out require local access. Antigravity needs a keyring available to the SSH session.

## Recover an interrupted switch

Cancelling before a new login is created attempts to restore the previous sign-in. If the switch was interrupted, close the harness and use **Recover switch** or `rigrune account recover codex`. If another process changed the live account, RigRune stops. Inspect the current account before trying another switch.
