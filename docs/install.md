# Installation

RigRune runs on Linux. Install the desktop build for the graphical interface and CLI together. The smaller CLI build is enough for a remote machine.

=== "Desktop package"

    Open a RigRune `.deb` or `.rpm` package for your distribution in its software installer. Launch **RigRune** from the applications menu.

    If you have the x86-64 AppImage, run these commands in the download directory.

    ```bash
    chmod +x RigRune-x86_64.AppImage
    ./RigRune-x86_64.AppImage
    ```

    If FUSE is unavailable, try `./RigRune-x86_64.AppImage --appimage-extract-and-run`. The AppImage does not put a standalone `rigrune` on your PATH.

=== "CLI from source"

    Install Git and Rust with Cargo. Build the repository's locked dependencies.

    ```bash
    git clone https://github.com/pitchaya-s/rigrune.git
    cd rigrune
    cargo install --locked --path .
    rigrune --version
    ```

    If your shell cannot find the command, check that `$HOME/.cargo/bin` is on your PATH.

=== "Desktop from source"

    Install Git, Rust, Node.js 24 and the [Tauri Linux prerequisites](https://v2.tauri.app/start/prerequisites/).

    ```bash
    git clone https://github.com/pitchaya-s/rigrune.git
    cd rigrune
    npm ci
    npm run build
    cargo install --locked --features desktop --path .
    rigrune
    ```

=== "Browser package"

    With Python 3 installed, extract the Linux browser bundle and start a local session.

    ```bash
    tar -xzf RigRune-browser-x86_64.tar.gz
    cd RigRune-browser
    ./start --read-only
    ```

    Keep the terminal open. The URL contains a session secret. Keep it private. Press **Ctrl+C** to stop. Run `./start` without the flag when you want edits to affect the machine.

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
