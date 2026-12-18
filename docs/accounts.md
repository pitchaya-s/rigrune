# Accounts and sign-in

Go to **Usage & accounts → Accounts**. The account list groups matching identities. **Active in** shows which harnesses currently use that identity. Edit the label to give an account a local nickname. This leaves the provider's account name unchanged.

```bash
rigrune accounts --identities
rigrune accounts --all-machines --identities
rigrune account status codex
```

Choose **Show harness details** to see individual installations, configured providers and actions. Select one machine before changing a sign-in.

![Example accounts with Active in badges, a saved sign-in and a five-hour quota](assets/accounts-light.png#only-light){ .preview loading=lazy }
![Example accounts with Active in badges, a saved sign-in and a five-hour quota](assets/accounts-dark.png#only-dark){ .preview loading=lazy }

In this example, the same OpenAI identity is active in two harnesses. The second OpenAI entry is a saved sign-in. Turn on **Show harness details** to choose which harness to switch.

## Add an account

Choose **Add account** for the harness you intend to use. To retain an existing supported sign-in, close running sessions and choose **Save and sign in** first.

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

1. Close active harness sessions. Under **Show harness details**, find the intended harness.
2. Choose **Switch to** beside a saved account and confirm the destination.
3. Launch the harness normally. Check the identity in **Accounts**.

```bash
rigrune account switch codex "name@example.org"
rigrune account status codex
```

A shell with a different configuration directory or an IDE with its own authentication can use a different account. Accounts sharing an email can be indistinguishable.

| Entry | What it keeps | How to remove it |
| --- | --- | --- |
| Saved sign-in | A session that can be restored while valid | Switch to it and sign out locally. |
| Remembered account | A name for a future login | **Forget account** removes the name. |

!!! warning "Protect the selected machine"
    Inactive file-based Codex ChatGPT and default Claude Code sign-ins are **unencrypted** in the owner-only directory `$XDG_DATA_HOME/rigrune/sign-ins`, usually `~/.local/share/rigrune/sign-ins`. Keep it out of shared and synchronized folders. Antigravity uses Linux Secret Service. Other storage modes may require native login.

## Sign in over SSH

[Register the machine](machines.md) first. The remote harness runs there and stores the sign-in there. Approve the request in your local browser.

```bash
rigrune --ssh lab account login claude --open
rigrune --ssh lab account status claude
```

SSH supports guided browser login, saved account switching and recovery. Terminal flows and sign-out require local access. Antigravity needs a keyring available to the SSH session.

## Recover an interrupted switch

Cancelling before a new login is created attempts to restore the previous sign-in. If the switch was interrupted, close the harness and use **Recover switch** or `rigrune account recover codex`. If another process changed the live account, RigRune stops. Inspect the current account before trying another switch.
