# MTGSim

MTGSim is a Magic: The Gathering simulator with one Rust rules engine and two front ends.
The first front end is a web table that a local Rust server hosts.
The second front end is a headless simulator that bots use to test decks against each other.

The project is at Phase 4: the rules engine implements deep abilities and effects, including the complete layer system with characteristic caching, triggered and replacement abilities, copiable values, and multi-face cards.
Rule 733 loop recording and repetition allow shortcuts for arbitrarily large combos, with rule 104.4b mandatory loop draw detection.
A dedicated scenario test framework in `crates/mtg-scenario` runs deterministic rules verification scripts against synthetic cards.
The web table UI supports hotseat play, manual and automatic mana payment, targeting arrows, pile-aware combat declaration modals, visual combat damage smashing, interactive stack triggers, multi-face selection, loop controls, and procedural sound effects.
The plan is in [docs/plan.md](docs/plan.md), and the tasks for the next phases are in [TODO.md](TODO.md).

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
cargo xtask parse-coverage --sample "<unparsed span>"
```

The first command prints the overall share of fully parsed cards, the count of cards using an override, a breakdown of legal cards and coverage per format (Standard, Pioneer, Modern, Legacy, Vintage, Commander, Pauper), and the 30 most common unparsed spans.
The `--db` option reads an alternate SQLite card database file.
The `--sample` command prints example cards for one span.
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

The TypeScript types for these messages are generated into `apps/web/src/generated` by `cargo test`.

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
- **Procedural audio:** Procedural Web Audio effects for card movements, clicks, confirmations, phase changes, and damage smashing, with a top-bar mute control.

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

```sh
cargo run -p mtg-sim -- --version
```

The command prints the engine version.
The simulator itself arrives in Phase 5.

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
`mtg-sim` starts it as `stdio:<command>`, sends `hello` and then a `seatView` for each decision, and reads a `decision` line back.
`crates/mtg-py/examples/stdio_bot.py` is a complete example, and `docs/bot-protocol.md` has the messages and a full exchange.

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
When the local card data exists in `.cache/cards.sqlite`, the check also fails on any sentence of 45 characters or more that matches real Oracle text.
Tests and fixtures use invented cards with invented wording.
See the [Fan Content Policy notes](docs/fan-content-policy.md) for what a public release requires.
See the [Scryfall integration notes](docs/scryfall.md) for data and API policies.
