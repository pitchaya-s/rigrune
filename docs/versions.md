# Versions and upgrades

Under **Usage & accounts → Accounts**, select a machine and enable **Show harness details**. Each supported installation shows its detected CLI version. Compare the installed version with what your shell resolves if you have several installations.

```bash
rigrune versions
rigrune versions codex claude --check
rigrune --ssh lab versions --check
```

**Check for updates** queries release sources such as npm, GitHub, the Antigravity update manifest or the CLI's own check command. An unavailable check leaves the installed version visible.

![Harness details showing a sample Codex upgrade and an up-to-date Claude Code installation](assets/versions-light.png#only-light){ .preview loading=lazy }
![Harness details showing a sample Codex upgrade and an up-to-date Claude Code installation](assets/versions-dark.png#only-dark){ .preview loading=lazy }

The example versions illustrate two outcomes. Codex offers an upgrade action while Claude Code is already up to date. Your results depend on the selected machine and installer.

## Upgrade a harness

1. Select **Upgrade to** for an eligible standalone installation.
2. Check the machine, binary, version and updater command before confirming.
3. RigRune rechecks the version before running the updater and verifies the result afterward.

The terminal prompts for confirmation by default.

```bash
rigrune upgrade codex
rigrune versions codex
```

If no upgrade action appears, check how the tool was installed. Use its original package manager when appropriate. To update RigRune itself, repeat the relevant [installation steps](install.md) with the new build on each machine.
