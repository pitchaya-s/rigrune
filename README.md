<p align="center">
  <img src="ui/mark.svg" width="80" height="80" alt="">
</p>

<h1 align="center">RigRune</h1>

Manage coding agent skills, MCP servers and settings across projects on Linux.

## Install on Linux

Open the `rigrune` desktop package (`.deb` or `.rpm`) with your software installer, then launch **RigRune** from the applications menu.

To install from source, install Rust, Node.js 24 and the [Tauri Linux prerequisites](https://v2.tauri.app/start/prerequisites/), then run these commands from the repository root.

```sh
npm ci
npm run build
cargo install --locked --features desktop --path .
rigrune
```

[MIT license](LICENSE)
