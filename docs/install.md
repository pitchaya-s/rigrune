# Installation

RigRune runs on Linux. There are no prebuilt downloads yet, so you build it from this repository. The desktop build includes the CLI. The CLI build on its own is enough for a remote machine.

=== "CLI"

    Install Git and Rust with Cargo, then build the locked dependencies.

    ```bash
    git clone https://github.com/pitchaya-s/rigrune.git
    cd rigrune
    cargo install --locked --path .
    rigrune --version
    ```

    If your shell cannot find the command, check that `$HOME/.cargo/bin` is on your PATH.

=== "Desktop"

    Install Git, Rust, Node.js 24 and the [Tauri Linux prerequisites](https://v2.tauri.app/start/prerequisites/).

    ```bash
    git clone https://github.com/pitchaya-s/rigrune.git
    cd rigrune
    npm ci
    npm run build
    cargo install --locked --features desktop --path .
    rigrune
    ```

    Running `rigrune` with no arguments opens the window. Every CLI command still works from the same binary.

=== "Distribution package"

    To install through your package manager, build `.deb` and `.rpm` files with [nFPM](https://nfpm.goreleaser.com/). You need everything the desktop build needs.

    ```bash
    git clone https://github.com/pitchaya-s/rigrune.git
    cd rigrune
    npm ci
    packaging/build.sh
    ls target/packages
    ```

    The script builds a CLI package and a desktop package for each format. Install one with your distribution's tools, for example `sudo apt install ./target/packages/rigrune_*.deb`.

## Connect GitHub (recommended)

Discover reads skills straight from GitHub. Without a token, GitHub allows 60 API requests an hour from your IP address, and browsing a few large repositories can use them up. With a token the limit is 5,000 an hour.

RigRune doesn't need a token of its own. It uses the first one it finds:

1. The `GH_TOKEN` environment variable
2. The `GITHUB_TOKEN` environment variable
3. Your [GitHub CLI](https://cli.github.com/) sign-in

The GitHub CLI is the simplest option, and it also works for the desktop app when you start it from the applications menu, where variables set in your shell profile don't apply.

```bash
gh auth login
gh auth status
```

To use a variable instead, create a [fine-grained personal access token](https://github.com/settings/personal-access-tokens/new) with read-only access to public repositories, and export it as `GH_TOKEN`. For an [SSH machine](machines.md), set this up on that machine, because Discover runs there.

RigRune sends the token only to `api.github.com` and never stores it. See [Network and privacy](privacy.md#github-token).

## Check what RigRune found

Open **All resources**. An empty library is expected if the configured folders contain no supported resources. Open **Settings → Harnesses** to choose which tools appear. Enabling a harness does not install it.

![Empty library with the Add folder button](assets/install-light.png#only-light){ .preview loading=lazy }
![Empty library with the Add folder button](assets/install-dark.png#only-dark){ .preview loading=lazy }

Choose **Add folder** to scan an existing skill directory. If you’re starting from scratch, [create a sample skill](quickstart.md#1-write-a-skill) first.

If you installed the CLI, run these checks from the same user account as your coding tools.

```bash
rigrune harnesses
rigrune versions
rigrune list
```

Continue with [your first deployment](quickstart.md).
