<p align="center">
  <img src="ui/mark.svg" width="80" height="80" alt="">
</p>

<h1 align="center">RigRune</h1>

Manage coding agent skills, MCP servers and settings across projects on Linux.

## Documentation

[Documentation site](https://pitchaya-s.github.io/rigrune/) · [Installation](docs/install.md) · [First deployment](docs/quickstart.md) · [Command reference](docs/commands.md)

- [Organize the library](docs/library.md), [discover skills and MCP servers](docs/discover.md) and [deploy collections](docs/deploy.md).
- [Connect SSH machines](docs/machines.md), [switch accounts](docs/accounts.md), [track usage](docs/usage.md) and [check versions](docs/versions.md).
- [Settings and shortcuts](docs/settings.md) · [Troubleshooting](docs/troubleshooting.md)

## Quick start on Linux

Build the command line with Rust from the repository root.

```sh
cargo install --locked --path .
rigrune --help
```

For the desktop build, install Rust, Node.js 24 and the [Tauri Linux prerequisites](https://v2.tauri.app/start/prerequisites/).

```sh
npm ci
npm run build
cargo install --locked --features desktop --path .
rigrune
```

## Preview the documentation

The site uses MkDocs with Material. Run these commands from the repository root with Python 3.

```sh
python3 -m venv .venv
. .venv/bin/activate
python -m pip install -r requirements-docs.txt
mkdocs serve
```

Open [the local site](http://127.0.0.1:8000/). Run `mkdocs build --strict` to validate the documentation and generate the static site in `site/`.

[MIT license](LICENSE)

### Refresh documentation screenshots

The capture script uses the desktop test fixture, temporary libraries and sample provider data. It needs Chromium available to Playwright. Set `CHROME` to a local Chromium executable if needed.

```sh
npm ci
npm run build
cargo build --locked
node scripts/docs-images.mjs
```

Run from the repository root. Each guide uses Material’s `#only-light` and `#only-dark` image variants. Check both schemes after changing screenshots.

## Publish the documentation

From an up-to-date `main` checkout with the documentation environment active, run `mkdocs gh-deploy --strict`. This builds the site and pushes the generated files to the `gh-pages` branch. GitHub Pages serves its root directory.
