# Contributing to RigRune

Thanks for helping. Bug reports, harness fixes and documentation corrections are all welcome. For a larger change, open an issue first so we can agree on the approach.

## Set up

You need Rust (stable), Node.js 24 and, for the desktop window, the [Tauri Linux prerequisites](https://v2.tauri.app/start/prerequisites/).

```sh
npm ci
npm run desktop        # build the interface and open the desktop app
cargo run -- --help    # CLI only, no system libraries needed
```

The CLI and the interface share one request format, defined in `src/library/request.rs`. The desktop app sends the same requests the CLI's `serve-stdio` mode accepts over SSH.

## Test

Run everything CI runs before you open a pull request.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
npx prettier --check ui tests scripts
npm test               # Rust tests and interface unit tests
npm run test:desktop   # builds, then drives the interface in Chromium
```

The desktop tests need a Chromium that Playwright can launch. Install one with `npx playwright-core install chromium`, or set `CHROME` to a local Chromium executable. They use temporary home directories and never touch your own harness configuration.

The keyring test is skipped by default because it writes to your real keyring. To run it inside a desktop session:

```sh
RIGRUNE_REQUIRE_KEYRING=1 cargo test round_trip_through_the_desktop_keyring -- --ignored
```

## Harness changes

Harness paths live in `src/inventory/harnesses.rs`, and usage log parsers in `src/library/usage.rs`. Agent and command formats are translated in `src/native/translate.rs`. When a harness changes its format, include a sample of the new file in a test, with personal data removed. Every change to a harness needs a test.

## Model prices

`ui/usage/model-prices.json` is generated from LiteLLM's price list. Refresh it with:

```sh
node scripts/update-prices.mjs
```

Check the diff for implausible prices before committing.

## Technologies

`src/stack/rules.json` says which packages and files belong to which technology. It is generated from the rules of [stack-analyser](https://github.com/specfy/stack-analyser):

```sh
git clone --depth 1 https://github.com/specfy/stack-analyser /tmp/stack-analyser
node scripts/update-stack-rules.mjs /tmp/stack-analyser
```

Add what is missing there to `src/stack/own.json`.

`src/stack/choices.json` says which skills and MCP servers public projects choose for each technology. [Suggestions for a project](docs/projects.md#how-rigrune-picks) come from it. `.github/workflows/choices.yml` counts more projects every night and puts the new table on the `data` branch, where RigRune gets it once a week. What it found stays in the run as `projects.jsonl`, with hashes in place of the names of projects and people.

Before a release, bring the table in the repository up to date from the last run:

```sh
cargo build --release
gh run download RUN --name projects --dir /tmp/choices
node scripts/update-choices.mjs /tmp/choices --minutes 0
```

Read the diff before you commit it. A skill that nobody knows shouldn't be near the top, and people can install a new MCP server from **Not in your library** once it's in this file.

## Documentation

The guides in `docs/` are built with MkDocs Material. Preview them with Python 3:

```sh
python3 -m venv .venv
. .venv/bin/activate
python -m pip install -r requirements-docs.txt
mkdocs serve
```

Run `mkdocs build --strict` before you push. Pushing to `main` publishes the site through [the documentation workflow](.github/workflows/docs.yml).

### Screenshots

The guides and the README have light and dark screenshots, taken from the desktop test fixture with sample data:

```sh
npm run build
cargo build --locked
node scripts/docs-images.mjs
node scripts/deploy-images.mjs
node scripts/readme-images.mjs
```

Check both colour schemes after regenerating.

The harness badges in the README come from `node scripts/harness-badges.mjs`, which asks shields.io for them.

## Pull requests

Keep each pull request to one change. Describe what a user will notice, and add screenshots for interface changes. Write interface text in sentence case, with plain verbs, and say what will happen ("Apply to 2 machines", not "Submit").

## Check the Cargo package

The crate ships the compiled interface so desktop installs work without Node.js. Build it from the locked dependencies before packaging. Cargo includes the generated files under `dist/` even though Git ignores them. Cargo treats these files as uncommitted, so check that the source tree is clean and review the file list before using `--allow-dirty` for the dry run or publication.

```sh
npm ci
npm run build
test -z "$(git status --porcelain)" || exit 1
cargo package --locked --list --allow-dirty
cargo publish --locked --dry-run --allow-dirty
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml)
cargo build --locked --features desktop --manifest-path "target/package/rigrune-$version/Cargo.toml"
```

Check that the packaged desktop build succeeds before publishing from the same checkout.
