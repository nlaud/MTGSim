# MTGSim

MTGSim is a Magic: The Gathering simulator with one Rust rules engine and two front ends.
The first front end is a web table that a local Rust server hosts.
The second front end is a headless simulator that bots use to test decks against each other.

The project is at Phase 0: the app shell loads and shows the engine version, and there is no game logic yet.
The plan for the next phases is in [TODO.md](TODO.md).

## Prerequisites

- Rust through [rustup](https://rustup.rs).
  The toolchain version is pinned in `rust-toolchain.toml`, and rustup installs it on the first build.
- Node.js 22 or newer.
- pnpm 11.

## Run the app

Install the dependencies and build the web app:

```sh
pnpm install
pnpm build
```

Start the local server:

```sh
cargo run -p mtg-server
```

Open http://127.0.0.1:7878 in your browser.
The server listens on the loopback address only.
Use `--port` to change the port and `--web-dir` to serve a different build directory.

## UI development

Run the server in one terminal:

```sh
cargo run -p mtg-server
```

Run the Vite development server in another terminal:

```sh
pnpm dev
```

Vite reloads the page on every change and sends `/api` requests to the server on port 7878.

## Simulator

```sh
cargo run -p mtg-sim -- --version
```

The command prints the engine version.
The simulator itself arrives in Phase 5.

## Checks

CI runs these commands, and all of them must pass with zero warnings:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
pnpm lint
pnpm format:check
pnpm typecheck
pnpm test
pnpm build
pnpm e2e
cargo xtask content-check
```

`pnpm e2e` builds the web app, starts the server and runs the browser test.
Install the test browser once with `pnpm --filter web exec playwright install chromium`.

## Rules text

Download the newest Comprehensive Rules text into `docs/rules/`:

```sh
cargo xtask rules-update
```

When an earlier copy exists, the command lists the rule numbers that were added, removed or changed.
`cargo xtask rules-diff <old> <new>` compares two local copies.
See the [rules README](docs/rules/README.md) for details.

## Content policy

MTGSim is an unofficial fan project, and Wizards of the Coast does not approve or endorse it.
Rules text, card text, card images and data from Scryfall are owned by Wizards of the Coast and are never committed to this repository.
`cargo xtask content-check` enforces this in CI, and code and tests refer to rules by number only.
See the [Fan Content Policy notes](docs/fan-content-policy.md) for what a public release requires.
