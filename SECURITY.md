# Security policy

RigRune handles sign-in files and runs commands on your machines, so we take reports seriously.

## Report a vulnerability

Report privately through GitHub: open the repository's **Security** tab and choose **Report a vulnerability**. Do not open a public issue.

Include the RigRune commit or version, your distribution, and the steps to reproduce. You should get a first reply within seven days. We'll agree a disclosure date with you once a fix is ready.

## Supported versions

There are no releases yet. Fixes go to the `main` branch.

## Scope

These are in scope:

- Reading or leaking saved sign-ins, keyring items or GitHub tokens
- Running code from a skill or MCP server before you choose to install it
- Writing outside the paths shown in a deployment review
- Commands run on an SSH machine that you did not request
- Links opened in the browser that bypass the sign-in host checks

These are out of scope:

- What a skill or MCP server does after you install it. Review every file before installing, especially those RigRune marks as runnable.
- The behaviour of third-party skill directories, harnesses and providers
- Attacks that need an attacker already running code as your user

## How RigRune protects sign-ins

Inactive sign-ins are kept in the Secret Service keyring (GNOME Keyring, KWallet) and are only read while it is unlocked. Without a keyring they are written to an owner-only file (mode 0600) under `~/.local/share/rigrune`. External tools such as `ssh`, `curl` and `busctl` are run only from root-owned system directories, never from `PATH`. A GitHub token is passed to `curl` on standard input and is never stored.
