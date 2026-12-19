# Installation

RigRune runs on Linux. Use a prebuilt package to skip compilation. For other architectures or older systems, try [building with Cargo](#install-with-cargo).

## Prebuilt Linux packages

Download one build for **x86-64 Linux with glibc 2.39 or newer**. Choose **Desktop + CLI** for a graphical window or **CLI only** for a terminal or SSH machine. Both install the same `rigrune` command.

| Format | Desktop + CLI | CLI only |
| --- | --- | --- |
| Debian / Ubuntu | [Download .deb](https://github.com/pitchaya-s/rigrune/releases/download/v0.1.0-alpha.1/rigrune-0.1.0-alpha.1-linux-x86_64.deb) | [Download CLI .deb](https://github.com/pitchaya-s/rigrune/releases/download/v0.1.0-alpha.1/rigrune-cli-0.1.0-alpha.1-linux-x86_64.deb) |
| Fedora | [Download .rpm](https://github.com/pitchaya-s/rigrune/releases/download/v0.1.0-alpha.1/rigrune-0.1.0-alpha.1-linux-x86_64.rpm) | [Download CLI .rpm](https://github.com/pitchaya-s/rigrune/releases/download/v0.1.0-alpha.1/rigrune-cli-0.1.0-alpha.1-linux-x86_64.rpm) |
| Other Linux | [Download .tar.gz](https://github.com/pitchaya-s/rigrune/releases/download/v0.1.0-alpha.1/rigrune-0.1.0-alpha.1-linux-x86_64.tar.gz) | [Download CLI .tar.gz](https://github.com/pitchaya-s/rigrune/releases/download/v0.1.0-alpha.1/rigrune-cli-0.1.0-alpha.1-linux-x86_64.tar.gz) |

Download [SHA256SUMS](https://github.com/pitchaya-s/rigrune/releases/download/v0.1.0-alpha.1/SHA256SUMS) into the same directory as your package. Run `sha256sum --check --ignore-missing SHA256SUMS` there and check that your file passes.

Use the command for your distribution. For CLI only, replace `rigrune-` at the start of the filename with `rigrune-cli-`.

```bash
# Debian or Ubuntu
sudo apt install ./rigrune-0.1.0-alpha.1-linux-x86_64.deb

# Fedora
sudo dnf install ./rigrune-0.1.0-alpha.1-linux-x86_64.rpm
```

For a tar archive, extract it and run `./rigrune` inside the extracted directory. The desktop archive needs GTK 3 and WebKitGTK 4.1 installed on the system.

## Install with Cargo

Install a current stable Rust toolchain and a C compiler. The commands below select the [first alpha on crates.io](https://crates.io/crates/rigrune/0.1.0-alpha.1). For SSH deployments, use the same version at both ends.

=== "CLI"

    ```bash
    cargo install --locked --version 0.1.0-alpha.1 rigrune
    rigrune --version
    ```

=== "Desktop"

    Install the [Tauri Linux prerequisites](https://v2.tauri.app/start/prerequisites/). The crate includes the built interface, so you can skip Node.js and npm.

    ```bash
    cargo install --locked --version 0.1.0-alpha.1 --features desktop rigrune
    rigrune
    ```

    Running `rigrune` with no arguments opens the window. Every CLI command still works from the same binary.

=== "From source"

    To build the desktop app from the release tag, install Git, Node.js 24 and the Tauri prerequisites above.

    ```bash
    git clone --branch v0.1.0-alpha.1 --depth 1 https://github.com/pitchaya-s/rigrune.git
    cd rigrune
    npm ci
    npm run build
    cargo install --locked --features desktop --path .
    rigrune
    ```

    For the CLI alone, run `cargo install --locked --path .` after entering the repository. Skip the npm commands.

=== "Build packages"

    To install through your package manager, build `.deb` and `.rpm` files with [nFPM](https://nfpm.goreleaser.com/). Install the tools listed under **From source**.

    ```bash
    git clone --branch v0.1.0-alpha.1 --depth 1 https://github.com/pitchaya-s/rigrune.git
    cd rigrune
    npm ci
    packaging/build.sh
    ls target/packages
    ```

    The script in the alpha tag builds a CLI package and a desktop package for each format. Install one with your distribution's tools, for example `sudo apt install ./target/packages/rigrune_*.deb`.

Run `rigrune --version` to verify that it prints `rigrune 0.1.0-alpha.1`. If your shell cannot find a Cargo installation, check that `$HOME/.cargo/bin` is on your PATH.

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
