<p align="center">
  <img src="ui/mark.svg" width="80" height="80" alt="">
</p>

<h1 align="center">RigRune</h1>

Manage coding agent skills, MCP servers and settings across projects on Linux.

## Command line

Build just the CLI with Rust, or use the same commands with the desktop binary.

```sh
cargo install --locked --path .
rigrune accounts --identities
rigrune usage --by model
rigrune versions --check
rigrune --help
```

Change **Settings → Appearance → UI size** to scale the entire interface on this device. Choose 80%, 90%, 100% (default), 110%, 125% or 150%.

Run `rigrune --help` to explore the CLI. Open the updated GUI once to import existing preferences. Reload it after changing settings with the CLI.

## Install on Linux

Open the `rigrune` desktop package (`.deb` or `.rpm`) with your software installer, then launch **RigRune** from the applications menu.

To install from source, install Rust, Node.js 24 and the [Tauri Linux prerequisites](https://v2.tauri.app/start/prerequisites/), then run these commands from the repository root.

```sh
npm ci
npm run build
cargo install --locked --features desktop --path .
rigrune
```

## Check harness versions

Under **Usage & accounts → Accounts**, enable **Show harness details** to see detected CLI versions on the selected machine. **Check for updates** compares enabled installations with published releases using npm, GitHub, Antigravity’s update manifest or the CLI’s check command. An unavailable check leaves the installed version visible.

For supported standalone installations, select **Upgrade to** and review the target machine and updater command. RigRune rechecks the versions before running the CLI’s updater and verifies the installed version afterward. Package-managed installations may need their original installer. Update RigRune on both sides for SSH.

## Sign in and switch accounts

Under **Usage & accounts → Accounts**, select one machine and choose **Add account**. For SSH, update RigRune on both machines. The selected machine runs the harness and stores the sign-in. Approval happens in your browser. Open only links for a sign-in you started on a trusted machine.

- **Claude Code and Antigravity** show a browser link. Paste the authorization code into RigRune if prompted.
- **Codex, GitHub Copilot and Kiro** show a device code. Enter or verify it on the provider’s page. RigRune checks for completion automatically.

For Codex, Claude Code or Antigravity, close running sessions first. Choose **Save and sign in** to keep the current login on the selected machine. Cancelling before the CLI creates a new sign-in attempts to restore the previous one. To return to a saved login, enable **Show harness details**, choose **Switch to** under the harness and confirm. This also works if you cancel the new login.

For local terminal-only flows or **Use terminal**, RigRune detects an installed Linux terminal. To choose one, set `TERMINAL` to an installed executable name or absolute path without flags, for example `TERMINAL=kitty rigrune`.

Start `codex`, `claude` or `agy` normally. Apps using the same default sign-in can pick up the selected account. An IDE with separate authentication or a shell using another configuration directory can still use a different account.

- **Saved sign-in** can be switched back without another browser login while the session remains valid. To end a saved session, activate it and use **Sign out**.
- **Remembered account** stores only a name. Switching requires the harness’s login flow. **Forget account** removes the name.
- **Recover switch** restores the previous sign-in after an interrupted change. Close the harness before recovery. If the live sign-in has changed externally, RigRune stops to preserve it.

RigRune supports file-based ChatGPT sign-ins, Claude Code’s default local account storage and Antigravity CLI on Linux Secret Service. Inactive Codex and Claude sign-ins are sensitive, unencrypted files in the owner-only directory `$XDG_DATA_HOME/rigrune/sign-ins` (usually `~/.local/share/rigrune/sign-ins`). Keep this directory private and out of sync folders. Antigravity sign-ins stay in the OS keyring. Different accounts with the same email cannot be distinguished. Other storage modes can use native sign-in.

OpenCode and Kilo Code support provider selection. Terminal flows and sign-out are local only. SSH supports browser sign-in, saved account selection and recovery. A remote keyring must be available to the SSH session.

[MIT license](LICENSE)
