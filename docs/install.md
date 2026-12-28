# Installation

RigRune runs on Linux and macOS. On Linux, use a prebuilt package to skip compilation. For a [Mac](#macos), another architecture or an older system, [build it with Cargo](#install-with-cargo).

## Prebuilt Linux packages

Download one build for **x86-64 Linux with glibc 2.39 or newer**. Choose **Desktop + CLI** for a graphical window or **CLI only** for a terminal or SSH machine. Both install the same `rigrune` command.

| Format | Desktop + CLI | CLI only |
| --- | --- | --- |
| Debian / Ubuntu | [Download .deb](https://github.com/pitchaya-s/rigrune/releases/download/v0.1.0-beta.7/rigrune-0.1.0-beta.7-linux-x86_64.deb) | [Download CLI .deb](https://github.com/pitchaya-s/rigrune/releases/download/v0.1.0-beta.7/rigrune-cli-0.1.0-beta.7-linux-x86_64.deb) |
| Fedora | [Download .rpm](https://github.com/pitchaya-s/rigrune/releases/download/v0.1.0-beta.7/rigrune-0.1.0-beta.7-linux-x86_64.rpm) | [Download CLI .rpm](https://github.com/pitchaya-s/rigrune/releases/download/v0.1.0-beta.7/rigrune-cli-0.1.0-beta.7-linux-x86_64.rpm) |
| Arch Linux | [Download .pkg.tar.zst](https://github.com/pitchaya-s/rigrune/releases/download/v0.1.0-beta.7/rigrune-0.1.0beta7-1-x86_64.pkg.tar.zst) | [Download CLI .pkg.tar.zst](https://github.com/pitchaya-s/rigrune/releases/download/v0.1.0-beta.7/rigrune-cli-0.1.0beta7-1-x86_64.pkg.tar.zst) |
| Other Linux | [Download .tar.gz](https://github.com/pitchaya-s/rigrune/releases/download/v0.1.0-beta.7/rigrune-0.1.0-beta.7-linux-x86_64.tar.gz) | [Download CLI .tar.gz](https://github.com/pitchaya-s/rigrune/releases/download/v0.1.0-beta.7/rigrune-cli-0.1.0-beta.7-linux-x86_64.tar.gz) |

Download [SHA256SUMS](https://github.com/pitchaya-s/rigrune/releases/download/v0.1.0-beta.7/SHA256SUMS) into the same directory as your package. Run `sha256sum --check --ignore-missing SHA256SUMS` there and check that your file passes.

Use the command for your distribution. For CLI only, replace `rigrune-` at the start of the filename with `rigrune-cli-`.

```bash
# Debian or Ubuntu
sudo apt install ./rigrune-0.1.0-beta.7-linux-x86_64.deb

# Fedora
sudo dnf install ./rigrune-0.1.0-beta.7-linux-x86_64.rpm

# Arch Linux
sudo pacman -U ./rigrune-0.1.0beta7-1-x86_64.pkg.tar.zst
```

For a tar archive, extract it and run `./rigrune` inside the extracted directory. The desktop archive needs GTK 3 and WebKitGTK 4.1 installed on the system.

## Install with Cargo

Install a current stable Rust toolchain and a C compiler. The commands below select the [latest beta on crates.io](https://crates.io/crates/rigrune/0.1.0-beta.7). For SSH deployments, use the same version at both ends.

=== "CLI"

    ```bash
    cargo install --locked --version 0.1.0-beta.7 rigrune
    rigrune --version
    ```

    [cargo-binstall](https://github.com/cargo-bins/cargo-binstall#installation) can skip the compilation. On x86-64 Linux with glibc 2.39 or newer it downloads the CLI from the GitHub release. On other systems it compiles RigRune as above. To update, run it again with the newer version.

    ```bash
    cargo binstall --locked rigrune@0.1.0-beta.7
    ```

=== "Desktop"

    On Linux, install a C compiler and the WebKitGTK development files first. Without them the build stops with **The system library `glib-2.0` required by crate `glib-sys` was not found**. On a Mac, the Xcode Command Line Tools are enough.

    ```bash
    # Debian or Ubuntu
    sudo apt install build-essential libwebkit2gtk-4.1-dev

    # Fedora
    sudo dnf install gcc webkit2gtk4.1-devel

    # Arch Linux
    sudo pacman -S --needed base-devel webkit2gtk-4.1
    ```

    For another system, see the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/). The crate includes the built interface, so you can skip Node.js and npm.

    ```bash
    cargo install --locked --version 0.1.0-beta.7 --features desktop rigrune
    rigrune
    ```

    Running `rigrune` with no arguments opens the window. Every CLI command still works from the same binary.

=== "From source"

    To build the desktop app from the release tag, install Git, Node.js 24 and the packages listed under **Desktop**.

    ```bash
    git clone --branch v0.1.0-beta.7 --depth 1 https://github.com/pitchaya-s/rigrune.git
    cd rigrune
    npm ci
    npm run build
    cargo install --locked --features desktop --path .
    rigrune
    ```

    For the CLI alone, run `cargo install --locked --path .` after entering the repository. Skip the npm commands.

=== "Build packages"

    The current source tree builds Arch Linux, Debian and RPM packages plus tar archives. Install [nFPM](https://nfpm.goreleaser.com/) and the tools listed under **From source**. These commands use the development branch.

    ```bash
    git clone --depth 1 https://github.com/pitchaya-s/rigrune.git
    cd rigrune
    npm ci
    packaging/build.sh
    ls target/packages
    ```

    The script writes a desktop package and a CLI package for each format plus `SHA256SUMS`. Choose one variant. For example, on Ubuntu use `sudo apt install ./target/packages/rigrune-[0-9]*.deb` in a fresh checkout.

Run `rigrune --version` to verify that it prints `rigrune 0.1.0-beta.7`. If your shell cannot find a Cargo installation, check that `$HOME/.cargo/bin` is on your PATH.

## macOS

macOS support is new. Each change to RigRune is built on a Mac with Apple silicon, where the tests of the library and the command line pass. The desktop app builds there too, but it has had little use so far. If something looks wrong, [report it](https://github.com/pitchaya-s/rigrune/issues/new/choose).

On a Mac, RigRune installs with Cargo. Install the Xcode Command Line Tools with `xcode-select --install` and a current stable Rust toolchain, then follow [Install with Cargo](#install-with-cargo). Start the app by running `rigrune`. The window opens on its own, so you can keep using the terminal or close it.

Two things differ from Linux:

- Claude Code and Antigravity keep their sign-in in the macOS Keychain. RigRune shows those accounts, but can't save them or switch between them. Codex accounts work as they do on Linux.
- To manage a Mac from another computer, turn on **System Settings → General → Sharing → Remote Login** on it first.

## Arch Linux

Download the Arch package from [Prebuilt Linux packages](#prebuilt-linux-packages) and install it with `pacman -U`. To build it yourself, follow **Build packages** above. From that checkout, verify the files and install the desktop package with pacman.

```bash
cd target/packages
sha256sum --check SHA256SUMS
sudo pacman -U ./rigrune-[0-9]*.pkg.tar.zst
```

Use `./rigrune-cli-*.pkg.tar.zst` for CLI only. If you have several versions in the directory, specify the exact filename. The desktop package includes the application menu entry and icon. Run `type -a rigrune` if a previous Cargo installation takes precedence over `/usr/bin/rigrune`.

## Desktop launchers and upgrades

These commands are available from **0.1.0-alpha.2**. To install the desktop build from a checkout with the packages listed under **Desktop**, run these commands in the repository root.

```bash
npm ci
npm run build
cargo install --locked --features desktop --path .
rigrune install-launcher
```

A standard Cargo desktop install also registers itself the first time you open `rigrune` with no arguments. The launcher points at the absolute binary path, so the desktop menu can find Cargo's copy even if its PATH differs from your shell. For a custom installation directory, run `install-launcher` from that binary. RigRune leaves custom launchers alone.

Run `rigrune self-update` to check crates.io on demand. Stable builds follow stable releases. Prerelease builds also see newer alphas and betas. For a Cargo install, review the proposed version and run the printed `rigrune self-update --apply VERSION` command. It retains desktop support. This checks published versions, so it cannot detect a newer commit with the same version. To refresh a source checkout, rebuild it from the desired revision.

For system packages, install the newer file with the same package manager. For archives, replace the extracted directory. Reopen RigRune after updating.

Shared MCP servers and translated hooks start RigRune from the place it had when you deployed them. After you move it, for example from a Cargo install to a package, **Deploy & sync** offers an update that points them at the new place. In the terminal, run `rigrune deploy --update`. For a server you shared without a deployment, open it in **MCP servers** and choose **Review connections**.

## Uninstall

Shared MCP servers and translated hooks need RigRune to run, so take your deployments out first:

1. In **Deploy & sync**, switch to **List** and choose **Remove all** for Home and for each project. [Whatever they replaced comes back](deploy.md#remove-a-deployment).
2. In **MCP servers**, set each server that is still shared to **Dedicated**.
3. Remove the package, for example with `sudo apt remove rigrune` or `cargo uninstall rigrune`.

Your library stays in `~/.local/share/rigrune`. It holds the skills you installed from Discover or moved into RigRune, and the backups behind **History**. Copy out what you want to keep before you delete it.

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

Choose **Add folder** in the empty library or go to **Settings → Resource folders** to scan an existing skill directory. If you’re starting from scratch, [create a sample skill](quickstart.md#1-write-a-skill) first.

If you installed the CLI, run these checks from the same user account as your coding tools.

```bash
rigrune harnesses
rigrune versions
rigrune list
```

Continue with [your first deployment](quickstart.md).
