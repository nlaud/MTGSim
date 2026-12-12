# MTGSim

MTGSim is a Magic: The Gathering simulator with one Rust rules engine and two front ends.
The first front end is a web table that a local Rust server hosts.
The second front end is a headless simulator that bots use to test decks against each other.

The project is at Phase 6: Commander and multiplayer support 2 to 4 player Free-for-All games with attacks on multiple players, commander tax, commander damage loss, and player elimination cleanup.
Deep abilities and effects include the complete layer system with characteristic caching, triggered and replacement abilities, copiable values, and multi-face cards.
Rule 733 loop recording and repetition allow shortcuts for arbitrarily large combos, with rule 104.4b mandatory loop draw detection.
A dedicated rules test framework in `crates/mtg-scenario` runs deterministic rules verification scripts in `tests/rules/` against synthetic cards.
The headless simulator plays random, heuristic and search bots over every core, keeps each game as a small replay, and writes statistics that link back to those replays.
Outside bots play through the same JSON protocol as the table, over stdio or WebSocket, or through the Python bindings.
The web table UI supports hotseat play, manual and automatic mana payment, targeting arrows, pile-aware combat declaration modals, visual combat damage smashing, interactive stack triggers, multi-face selection, loop controls, and procedural sound effects, and a replay viewer that steps through any game from any seat and takes over at any point.
The plan is in [docs/plan.md](docs/plan.md), and the tasks for the next phases are in [TODO.md](TODO.md).

## Prerequisites

- Rust through [rustup](https://rustup.rs).
  The toolchain version is pinned in `rust-toolchain.toml`, and rustup installs it on the first build.
  On Windows, the build links with `rust-lld`, which ships with the toolchain (see `.cargo/config.toml`).
  It still needs the Visual Studio Build Tools, for the C libraries and for the C code of `rusqlite`.
- [cargo-nextest](https://nexte.st), which runs the Rust tests: `cargo install cargo-nextest --locked`.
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
Use `--cache-dir` to change the card cache directory (defaults to `.cache`).
Use `--data-dir` to change the deck storage directory (defaults to `data`).
Use `--scryfall-api-base` to override the Scryfall API base URL for offline testing.

## Card data and decks

Card metadata and rulings download from Scryfall into a local SQLite database at `.cache/cards.sqlite`.
Card images download on demand into `.cache/images/`.
Decks are saved as JSON files in `data/decks/`.
Neither card data, nor cached images, nor user decks are ever committed to the repository.

To download or update card data, click the "Download card data" or "Check for updates" button in the web footer.
You can also update card data from the command line:

```sh
cargo xtask cards-update
```

Once card data is downloaded, the application works completely offline.

To see how much of the local card data the Oracle text parser understands, run:

```sh
cargo xtask parse-coverage
cargo xtask parse-coverage --db <path-to-cards.sqlite>
cargo xtask parse-coverage --sample "<pattern or clause>"
cargo xtask parse-coverage --set <code>
cargo xtask parse-coverage --json <file>
cargo xtask parse-coverage --compare <file>
cargo xtask parse-coverage --decks
cargo xtask parse-coverage --module <name>
```

The first command evaluates coverage against cards legal or restricted in at least one supported format (Standard, Pioneer, Modern, Legacy, Vintage, Commander, Brawl, Pauper) as the denominator, alongside the all-cards count and cards not legal in any supported format ("not planned").
Unparsed clauses are grouped by pattern key (card name as `~`, numbers as `N`, mana symbols as `{M}`, and other names neutralized) with one example clause shown per row.
The `--db` option reads an alternate SQLite card database file.
The `--sample` command prints example cards for one clause or pattern.
The `--set <code>` option restricts evaluation to cards first printed in that set.
The `--json <file>` option writes a baseline JSON report to `.cache/coverage/`.
The `--compare <file>` option reports cards that became parsed or unparsed since the baseline, with the overall delta.
The `--decks` option inspects every deck in `data/decks/` and reports flagged distinct cards with the reason for each flag.
The `--module <name>` option filters unparsed gaps by grammar module.
The report reads local data only and is never committed.

## Game server

The server runs games in memory.
Each game is reachable by id, and all messages are JSON.

- `POST /api/games` takes `{"deckSlugs": ["deck-a", "deck-b"], "seed": 7}` and returns `{"gameId": "..."}`.
  The seed is optional, and a `config` object (starting life, hand sizes, player count) is optional.
- `GET /api/games/{id}/ws?view=<seat index>` opens a WebSocket for one seat.
  `view=full` opens a socket with the full-information view, which may also send sandbox commands.
  The server sends `{"type": "seatView" | "fullView", "view": ..., "decisionRequest": ...}` on connect and after every accepted decision.
  The request appears only on the socket of the seat that must decide.
- A client sends `{"type": "decision", "decision": {"action": "keep"}}`.
  A refused decision returns `{"type": "error", "message": "..."}` on that socket only.
- `GET /api/games/{id}/replay` returns the replay file, and `POST /api/games/replay` with `{"replay": ..., "upto": 12}` starts a new game from it.

The TypeScript types for these messages are generated into `apps/web/src/generated` by the Rust tests.

## Table UI

The web table runs 2 to 4 seat games driven from any point of view:

- **Turn and phases:** A second bar displays the active player, turn number, and expandable turn phases (Beginning with Untap, Upkeep, Draw; Combat with its combat steps).
- **Two-row battlefield:** Creatures sit nearest the center line; lands and other permanents sit nearest the player's edge.
- **Piles with counts:** Identical permanents share a pile with up to 4 visual layers, with arbitrary-precision counts (even 10^12 tokens render with zero slowdown).
- **Interactive hand and zones:** Play lands by clicking legal cards, mulligan or bottom cards, pass priority, and inspect graveyard piles in place.
- **Spells and the stack:** Cast spells and activate abilities with visual target arrows, automated or manual mana payment, and stack inspection with response windows.
- **Priority:** Auto pass passes priority for each player the way MTG Arena does.
  It passes when there is nothing to do but pass, passes over the player's own spell on top of the stack, and holds when an opponent's spell is on top or when something just resolved.
  With an empty stack it holds only at the default stops: the player's own main phases, declare blockers and first strike damage steps, and the opponent's declare attackers, declare blockers, first strike damage and end steps.
  Full control (Control+Shift) stops the player at every priority.
  Space presses the main button: pass priority, or confirm attackers or blockers.
- **Combat declarations:** Attack or block with individual creatures or partial counts from token piles using an interactive quantity picker.
- **Combat damage:** Watch combat damage resolve with an animated smash sequence that reduces defending creature toughness and player life totals.
- **Card zoom:** Hovering or right-clicking a card displays a large card view positioned dynamically without obstructing the card being inspected.
- **Sandbox tools:** In the Sandbox view, create arbitrary token piles, move objects between zones, edit life totals in place, and rewind game state with the decision slider.
- **Triggers and replacements:** Reorder simultaneous triggers and choose replacement effect order interactively on the stack.
- **Multi-face cards:** Cast split, adventure, modal double-faced, and prototype cards through face-choice dialogs.
- **Loop shortcuts:** Record recurring loops and repeat them any number of times with instant fast-path resolution.
- **Commander and multiplayer:** Play 2 to 4 seat games in Free-for-All format with attacks on multiple defending players (rule 802).
  In 3 and 4 seat games, opponent seats sit side by side in turn order in the top row while the viewer seat occupies the bottom row with the hand dock.
  Commanders start face up in the command zone and cast directly from the second hand with accumulated commander tax (rule 903.8).
  When a commander moves to a graveyard, exile, hand or library, the owner chooses whether to return it to the command zone (rules 903.9a, 903.9b), with an optional auto-move toggle.
  Each seat header tracks combat damage dealt by each commander, highlighting warning thresholds and lethal damage at 21 (rule 903.10a).
  Seats can concede at any time from the seat menu, triggering object removal and game cleanup (rule 800.4a).
  The deck manager checks Commander and Brawl decks: deck size, one copy of each card, color identity, commander eligibility, partner and Background pairs, and companion conditions (rules 702.124, 702.139, 903.3 to 903.5, 903.12).
  A companion can be put into the hand for {3} once per game (rule 116.2g).
- **Procedural audio:** Procedural Web Audio effects for card movements, clicks, confirmations, phase changes, and damage smashing, with a top-bar mute control.

## Replay viewer

The Replays screen (top bar) opens a replay and steps through it on the table.
It steps forward and back, jumps to a turn or phase, switches between any seat and full information, and takes over from any step to play on by hand.

The Replays screen also starts runs of the simulator.
Choose the decks and a bot for each deck, then the seats, games, seed, format and which replays to keep.
A deck added twice plays mirror games, for example to compare its game length against itself with the game length against other decks.
The run plays on the server on every core but one, and the run page shows its progress with a Stop button.
A stopped run keeps the games it played, and its statistics count those games.
One run plays at a time.

Ways to open a game:

- **A run on the server:** the Replays screen lists the run folders in the runs folder of the server (`--runs-dir`, default `runs`).
  A run is a folder with a `replays.mtgpack` file, as written by `mtg-sim run --out runs/<name>` or started from the Replays screen.
  Open a run to see its statistics from `summary.json`: win rates with 95% intervals, average placement, the count of each place, matchups with the turns of their games, turn order, game length and mulligans.
  A mirror of one deck and bot has its own matchup row, which counts the wins of the copy that plays first.
  The Games tab lists its games with the decks, bots, placements, turns and mulligans of each seat.
  The list pages and filters on the server (winner, deck, opponent deck, turns, turn cap), so it stays fast for 100,000 games.
  The Games button of a deck or matchup row opens the games of that deck or pair of decks.
  A click on the name of a run renames its folder, the same way as the name of a deck.
  The delete button of a run deletes its folder after a confirmation.
- **A link:** `http://127.0.0.1:7878/replays?run=<name>&game=<n>` opens game `n` of a run directly.
  `/replays?run=<name>` opens the run, and `&view=stats` or `&view=games` picks its tab.
- **A file:** drop or choose a `.json` replay, an `.mtgr` file (one game) or an `.mtgpack` file (a run).
  A pack lists its games the same way as a run.

The server only opens runs from its runs folder, and a run name can never leave it.

Server endpoints:

- `GET /api/runs` lists the runs: name, date, games, kept games, decks, seats and bots, and the progress of a run that plays.
- `POST /api/runs` starts a run: `{"name", "decks", "bots", "players", "format", "games", "seed", "keep"}`.
  The decks are deck slugs, and the bots are `random`, `heuristic` or `search`, one for every deck or one for all.
- `GET /api/runs/{run}/status` returns the `summary.json` of the run, or its progress while it plays.
- `POST /api/runs/{run}/stop` stops a run that plays. The games already started finish.
- `PATCH /api/runs/{run}` renames a run folder: `{"name"}`. A run that plays must stop first.
  On Windows, the rename fails while another program, such as a second server on the same runs folder, has a file of the run open.
- `DELETE /api/runs/{run}` deletes a run folder. A run that plays must stop first.
- `GET /api/runs/{run}` returns the header of a run.
- `GET /api/runs/{run}/games?winner=&deck=&vs=&turns_min=&turns_max=&capped=&offset=&limit=` returns one page of the index.
  `winner` is a seat number from 0 or `none`, and `vs` is a deck that another seat played against `deck`.
- `POST /api/runs/{run}/games/{n}/open` returns a replay session of one game.
- `POST /api/replays` takes the bytes of a `.json`, `.mtgr` or `.mtgpack` file.
  A pack answers with its header and a `packId`, and `/api/packs/{id}`, `/api/packs/{id}/games` and `/api/packs/{id}/games/{n}/open` work like the run endpoints.
- `GET /api/replays/{id}/timeline`, `GET /api/replays/{id}/frame?at=<k>&view=full|<seat>` and `GET /api/replays/{id}/file` serve a session.

To try the viewer without a simulator run, `cargo run -p mtg-server --example pack_replays -- out.mtgpack a.json b.json` packs replay files (from `GET /api/games/{id}/replay`) into a pack with invented results.

## Fake Scryfall server

For end-to-end testing and offline development without querying Scryfall, run the synthetic fake server:

```sh
cargo run -p fake-scryfall -- --port 7879
```

Run the server against it with:

```sh
cargo run -p mtg-server -- --scryfall-api-base http://127.0.0.1:7879
```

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

`mtg-sim` plays bot games without a UI, in batches, one thread per core.
Every game gets its own seed, derived from the run seed and the game number, so a run repeats exactly.

```sh
cargo run --release -p mtg-sim -- run \
  --deck phase-7-red phase-7-green phase-7-blue \
  --bot heuristic --players 2 --games 10000 --seed 1 \
  --keep sample:200 --out runs/demo
```

Options of `run`:

- `--deck <slug|path>...`: deck slugs from `data/decks`, or paths to deck files.
- `--bot <random|heuristic|search[:rollouts=8,depth=2]|stdio:<command>>...`: one bot for every deck, or one bot for each deck in the same order.
  `stdio:<command>` starts the command for every seat it plays, see [Bots](#bots).
  Quote it as one argument, for example `--bot "stdio:python my_bot.py" heuristic`.
- `--players N`: seats per game, 2 to 4.
  One entrant per seat plays a fixed table.
  More decks than seats play every pod of decks, with every seat rotation, in turn.
  One deck alone plays itself.
- `--format <standard|pioneer|modern|legacy|vintage|commander|brawl|pauper|freeform>`: decks must be legal in the format, except for `freeform`.
- `--games N`, `--seed S`, `--threads N`, `--max-turns N` (default 60), `--max-decisions N` (default 20000).
  A game that reaches a cap stops, and the seats that are still alive share first place.
- `--max-step-decisions N` (default 200): how many decisions one seat may make in one step.
  A seat that makes more is counted as a bot loop and passes priority.
  A game that keeps looping after that is stopped and counted as capped.
  A seat that cancels a cast may not cast the same card again in the same step.
- `--keep <policy>`: which games keep a replay.
  `all` (the default with `--out`), `none`, `sample:<n>` (the same n games for the same seed), or `filter:<terms>`.
  Terms are comma joined and all must match: `winner=<deck slug>`, `turns>=N`, `turns<=N`, `capped`, `mulligans>=N`, `errors`, `seats=N`.
- `--out <dir>`: the run folder.
- `--output <json|csv|table>`: the summary printed on stdout.
  Progress goes to stderr.
- `--cache-dir`, `--data-dir`: where `cards.sqlite` and `decks/` are.
- `--server-url`: base of the replay links, default `http://127.0.0.1:7878`.

### Run folder

`--out runs/<name>` writes these files, and `/runs/` is ignored by git:

- `summary.json`: the run options, timing and all statistics.
- `decks.csv`: one row per deck and bot.
  Games, wins, draws, win rate with a 95% Wilson interval, average placement, placement counts, mulligans.
- `matchups.csv`: one row per pair of decks.
  In 2 seat games this is the head to head result.
  In larger games it counts which of the two placed higher.
  A matrix of the pairs is in `summary.json` and the table output for 3 or more decks.
- `games.csv`: one row per game, with its replay link when the game was kept and the error message when the engine failed.
  The `bot_loops` column counts how often the runner passed for a seat that looped.
- `replays.mtgpack`: the kept games, each as a deflated list of decisions.
  The header names the decks, so the replay viewer lists them by slug.
  Games are small, so keeping all of them for a large run is practical.

The summary also has the turn order split (play and draw for 2 seats, position N for more), game length in turns and decisions (mean, median, p90) and the mulligan rate.
A win is a sole first place.
Games that ended in an engine error are left out of the numbers and listed in `errors`.
Every row lists the game numbers behind it as ranges such as `0-99,205`, and links to the first kept game of that row.
A link looks like `http://127.0.0.1:7878/replays?run=<name>&game=<n>`.
The server opens runs from its `--runs-dir`.

### Replays

```sh
cargo run -p mtg-sim -- replay export --run runs/demo --game 3 --out game3.mtgr
cargo run -p mtg-sim -- replay export --run runs/demo --game 3 --out game3.json
```

`.mtgr` is the compact one game format, and `.json` is the plain replay file that the engine and the table UI read.

### Benchmarks

```sh
cargo bench -p mtg-sim
cargo run --release -p mtg-sim -- bench-check
```

The Criterion benches measure games per second for random and heuristic bots, `Game::clone` and `Game::determinize` on a mid game state.
`bench-check` plays a fixed workload of invented cards in a release build and fails when games per second fall below `crates/mtg-sim/perf-budget.json`.
The `bench` job in CI runs it.
The budget is set well under what CI measures, so only a real slowdown fails it.
Raise it when the simulator gets faster for good.

## Bots

A bot plays one seat of a game.
Every bot sees only a seat view and the pending decision request, never the hidden cards of the other seats.
There are four ways to write one.

**Rust.**
Implement the `Bot` trait of the `mtg-sim` crate.
`decide` gets a `BotContext` with the seat view, the request, a random generator, a bounded list of legal `candidate_decisions`, a lazy `all_legal_decisions` iterator and `sample_world()`, which samples a game that fits what the seat can see.
`RandomBot`, `HeuristicBot` and `SearchBot` are examples.

**stdio.**
Any program that reads and writes one JSON message a line can be a bot.
`mtg-sim run --bot "stdio:<command>"` starts the command through the system shell once for every seat it plays, sends `hello` and then a `seatView` for each decision, and reads a `decision` line back.
`crates/mtg-py/examples/stdio_bot.py` is a complete example, and `docs/bot-protocol.md` has the messages and a full exchange.
The `mtg-sim stdio-bot --bot <random|heuristic>` command is a built in stdio bot, so `--bot "stdio:mtg-sim stdio-bot --bot random"` plays a run against the process without any code.
A command that crashes, times out or sends a bad line is refused for the rest of the game, and the engine plays a legal decision for its seat.

**WebSocket.**
Create a game on the server with a built-in bot on the other seats, and connect to `/api/games/<id>/ws?view=<seat>`.
Both transports speak the same messages.

```sh
curl -X POST http://127.0.0.1:7878/api/games -H 'Content-Type: application/json' \
  -d '{"deckSlugs":["my-deck","my-deck"],"bots":[null,"heuristic"]}'
```

**Python.**
`mtgsim.MtgEnv` is a turn based multi-agent environment in the shape of PettingZoo's AEC API, without that dependency.
Set it up once with [uv](https://docs.astral.sh/uv/) from the repository root:

```sh
cd crates/mtg-py
uv sync          # creates .venv and builds the extension with maturin
uv run pytest    # the tests use the invented cards of the fake Scryfall server
uv run python examples/random_bot.py my-deck 2 5
```

```python
from mtgsim import MtgEnv

env = MtgEnv(["my-deck"], players=3, seed=1)
env.reset()
while env.agent_selection is not None:
    agent = env.agent_selection
    env.step(env.legal_actions(agent)[0])
print(env.rewards)
```

Seats are the agents `seat_0`, `seat_1` and so on.
`observe(agent)` is the seat view as a dict, `legal_actions(agent)` is a bounded list of legal actions, `all_legal_actions(agent)` is a lazy iterator over all of them, and `replay()` is the replay file that the replay viewer opens.

## Checks

CI runs these commands, and all of them must pass with zero warnings:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo nextest run --workspace
cargo test --workspace --doc
pnpm lint
pnpm format:check
pnpm typecheck
pnpm test
pnpm build
pnpm e2e
cargo xtask content-check
cargo xtask rules-coverage
```

`cargo xtask rules-coverage` validates test coverage against `tests/rules/manifest.toml` and the local Comprehensive Rules text in `docs/rules/` (skipped with a clear message when the rules text file is not present locally).

Each crate builds its integration tests as one binary, `crates/<crate>/tests/it/main.rs`, with one `mod` per test file.
A new test file in `crates/<crate>/tests/it/` runs only after `main.rs` declares it with `mod`.
Run one file with `cargo nextest run -p <crate> --test it <file>::`.

`pnpm e2e` builds the web app, builds the servers and runs the browser tests in parallel.
Install the test browser once with `pnpm --filter web exec playwright install chromium`.
It builds the servers with the `e2e` Cargo profile into `target/e2e`, apart from the dev builds in `target/debug`.

Each Playwright worker starts its own `mtg-server` (see `apps/web/e2e/fixtures.ts`), so workers share no card data, decks or runs.
The server of worker N listens on port 7900 + N, and keeps its files in `target/e2e-servers/wN`.
One fake Scryfall on port 7899 serves every worker.
`E2E_SERVER_PORT` and `E2E_FAKE_SCRYFALL_PORT` change the ports, and `E2E_WORKERS` changes the number of workers (half the cores, at most 6, by default).
Every spec imports `test` and `expect` from `e2e/fixtures.ts`, and a fresh server has the fake cards loaded.
A spec that needs a server with no card data calls `test.use({ cardData: 'none' })`.
In CI, `e2e-build` builds the servers and the web app once, and eight `e2e-shard` jobs run `playwright test --shard=i/8` on the build (`E2E_PREBUILT=1` skips the Cargo build).

### Disk space

Cargo never removes old build files, so `target` grows with every change.
Remove the build files that no build used in the last two weeks with [cargo-sweep](https://github.com/holmgr/cargo-sweep):

```sh
cargo install cargo-sweep
cargo sweep --time 14
```

`cargo clean` removes all of `target`, and the next build starts from nothing.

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
When the local card data exists in `.cache/cards.sqlite`, the check also fails on any sentence of 45 characters or more that matches real Oracle text.
Tests and fixtures use invented cards with invented wording.
See the [Fan Content Policy notes](docs/fan-content-policy.md) for what a public release requires.
See the [Scryfall integration notes](docs/scryfall.md) for data and API policies.
