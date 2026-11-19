# MTGSim TODO

The plan behind these tasks is in [docs/plan.md](docs/plan.md).

## Table UI

- [ ] Cards moving between zones glide from the old place to the new one, for every zone change.

## Phase 4 - Abilities and effects in depth

- [ ] Triggered abilities with counted triggers and player ordering (rule 603).
- [ ] Activated abilities and loyalty abilities (rules 602, 606).
- [ ] Static abilities and continuous effects with the full layer system, timestamps and dependencies (rules 611, 613).
- [ ] Characteristic caching so layers recompute only when something relevant changed.
- [ ] Replacement and prevention effects with affected-player ordering (rules 614-616).
- [ ] Copy effects and copiable values (rule 707).
- [ ] Auras, Equipment, Vehicles, planeswalkers, Sagas and battles.
- [ ] Modal spells, X costs, additional and alternative costs, cost reduction.
- [ ] Sacrifice costs ask which permanent to sacrifice, and count sacrifices of more than one.
- [ ] Resolution pauses for a choice in the middle of a spell, so a mana color is chosen before the effects after it.
- [ ] Gain control effects, and spells that make each opponent a separate target.
- [ ] Multi-face cards: split, double-faced, adventure, flip, prototype.
- [ ] Batch resolution: resolve K identical stack objects in one step when the result is provably the same as K single steps.
- [ ] Shortcuts and loops (rule 733): repeat a recorded sequence N times, with mandatory-loop draw detection (rule 104.4b).
- [ ] Coverage report per format in `cargo xtask parse-coverage`.
- [ ] Override file for cards whose text cannot be parsed yet, with a tracked count that must trend down.
- [ ] UI: hovering an ability on the stack draws an accent arrow from its source permanent and outlines it.
- [ ] UI: stack viewer with grouped triggers, trigger ordering, replacement choice prompts and a "why" inspector for computed characteristics.

Verify in the UI: build an infinite token combo, name a number of iterations, and watch the board stay responsive.

## Phase 5 - Headless simulator and bot API

- [ ] `Bot` trait: receives a seat view and a `DecisionRequest`, returns a choice.
- [ ] Built-in bots: random, rule-based heuristic, and a search bot using cheap state clones.
- [ ] Determinization: sample hidden zones consistent with one seat's view for search bots.
- [ ] Batch runner with a thread per core and one seed per game.
- [ ] Every bot game can write a replay file, with options to keep all games, a sample, or only games matching a filter.
- [ ] Replay files stay small enough to keep for every game of a large run.
- [ ] CLI: decks, bots, format, game count, seed, replay options, output as JSON and CSV.
- [ ] Statistics: win rate with confidence intervals, play and draw split, game length, mulligans, matchup matrix.
- [ ] Each statistics row links back to the replay files behind it.
- [ ] Benchmarks with Criterion and a tracked games-per-second budget in CI.
- [ ] Python bindings with a turn-based multi-agent environment interface.
- [ ] Language-neutral JSON protocol over stdio and WebSocket, shared with the UI.
- [ ] UI: replay viewer built as an extension of the table player.
      It opens a replay file, steps forward and back, jumps to a turn, and switches perspective between any seat and full information.
- [ ] UI: take over from any point of a replay and continue playing by hand.

Verify in the UI: run 100,000 bot games from the CLI, open any one of them in the replay viewer, and watch it from each seat's perspective.

## Phase 6 - Commander and multiplayer

- [ ] `Format` config: starting life, deck size, copy limit, sideboard, player count, mulligan and variant options.
- [ ] Free-for-All with attack multiple players (rules 802, 806).
- [ ] Players leaving the game and object cleanup (rule 800.4a).
- [ ] Commander: command zone, commander designation, tax, zone-change choice and commander damage (rules 903.3, 903.6-903.10).
- [ ] Commander deck validation: 100 cards, singleton and color identity (rules 903.4, 903.5).
- [ ] Partner, Background, companion and other commander variants.
- [ ] UI: 3 and 4 seat table layout, commander damage tracker, command zone.

Verify in the UI: play a four-seat Commander game from one browser, switching point of view each priority pass.

## Phase 7 - Coverage growth and new releases

- [ ] Work the coverage report from the most common unparsed phrase downward.
- [ ] Add a release checklist: refresh bulk data, diff the rules text, report coverage for the new set, add missing registry entries.
- [ ] Turn Scryfall rulings into scenario tests for cards with tricky interactions.
- [ ] Fuzz the engine with random bots and assert invariants after every decision.
- [ ] Differential checks against known results for well-documented interactions.
- [ ] Keep an explicit list of card families that will stay unimplemented, with the reason shown on the flag.

Verify in the UI: the number of flagged cards in real decks goes down release by release, and each remaining flag says why.

## Phase 8 - Online multiplayer

- [ ] Lobbies, seat assignment and reconnection.
- [ ] Spectators and replays shared by link.
- [ ] Timers and shortcut proposals between real players (rule 733.2).
- [ ] Accounts and server deployment.
- [ ] Show the unofficial Fan Content notice in the UI and in the README, as `docs/fan-content-policy.md` describes.
- [ ] Optional desktop packaging with Tauri around the same web UI.

Verify in the UI: two browsers on two machines play the same game with correct hidden information.

## Cross-cutting

- [ ] Snapshot tests for Oracle text to IR that read card text from the local cache and commit only card ids and IR.
- [ ] Rules scenario tests named by rule number.
- [ ] End-to-end browser tests for every UI flow, including screenshots.
- [ ] Keyboard control for every decision.
- [ ] Zero warnings policy for clippy, lint and tests, and no flaky tests.
