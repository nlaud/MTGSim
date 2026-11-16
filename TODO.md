# MTGSim - Plan and TODO

A Magic: The Gathering simulator with one Rust rules engine and two front ends.
The first front end is a web table where one person drives every seat and switches point of view.
The second front end is a fast headless simulator that bots call to test decks against each other.

A visual version of this plan, with a mock of the table, lives in `.lavish/project-plan.html`.
That page is local only and is not committed.
The rules reference is downloaded locally into `docs/rules/` and is not committed either.
See `docs/rules/README.md` for how to fetch it.

## Guiding principles

- One engine, many consumers.
  The UI, the bots, the network layer and the replay system all talk to the engine through the same decision protocol.
- Everything is counted.
  Permanents, stack objects, events, triggers, counters, mana and life all carry an exact quantity, so a billion identical tokens cost the same as one.
- Card behavior comes from Oracle text.
  The engine interprets a typed ability IR, and a parser compiles Oracle text into that IR.
  No card has hand-written Rust.
- New mechanics are additions, not rewrites.
  A new keyword is a registry entry, a new effect is one new IR node plus its interpreter, and a new format is one config value.
- The UI grows with the engine.
  Every phase ends with something that can be clicked through and checked by eye.
- Deterministic by construction.
  A seed plus the list of decisions reproduces any game exactly.
- Nothing owned by Wizards of the Coast goes into git.
  See the content policy below.

## Content policy

Rules text, card text, card images and anything cached from Scryfall are owned by Wizards of the Coast.
None of it is ever committed.

- [x] `.gitignore` covers `docs/rules/*` (except its README), `.cache/`, `data/`, bulk data files and `.lavish/`.
- [ ] All card data and images live in a local cache directory outside tracked paths.
- [ ] Code, tests and docs refer to rules by number only, never by quoted text.
- [ ] Tests that need real cards name them and load the text from the local cache at run time.
- [ ] Committed test fixtures use synthetic cards written for the test, not copies of real cards.
- [ ] CI downloads bulk data into a cache step and never stores it in the repository or in build artifacts.
- [ ] CI fails when a tracked file is an image, a bulk data file or a rules document.

## Architecture

```
crates/
  mtg-ir       Typed ability IR: abilities, effects, selectors, values, costs, durations
  mtg-core     Game state, counted groups, zones, decision protocol, rules engine (no IO)
  mtg-text     Oracle text tokenizer, grammar, AST, lowering to IR, coverage report
  mtg-cards    Scryfall client and cache, card database, decklists, format legality
  mtg-sim      Headless runner, Bot trait, built-in bots, statistics, replay files, CLI
  mtg-server   HTTP and WebSocket session host, per-seat views, image proxy cache
  mtg-py       Python bindings for bots (later phase)
apps/web       TypeScript UI, types generated from the Rust protocol
docs/rules     Local copy of the Comprehensive Rules (ignored by git)
tests/         Rules scenario scripts and golden replays
```

## Decisions (confirmed in review on 2026-11-16)

- App shell: web UI served by a local Rust server over WebSocket.
  The server is authoritative and sends each seat only what that seat may see.
  Hotseat play is one browser holding every seat, and online play later is the same seats on different connections.
- Frontend stack: React, TypeScript, Vite and Motion for shared-layout card movement.
- Number type: exact unbounded integers with an inline 64-bit fast path that promotes to a big integer on overflow.
- Unsupported cards: the simulator refuses decks that contain them, and the table loads them as inert cards with a visible warning.
- First card pool: a curated set of simple starter decks, then coverage-driven growth.
- Bot API order: Rust trait first, then Python bindings, then a language-neutral JSON protocol.

## Table UI spec (from review on 2026-11-16)

Palette:

- [ ] Neutral dark slate surfaces with a single blue accent, `#5aa8e3`.
      The accent marks the current phase, pile counts, the Pass priority button and card backs.
- [ ] Card art supplies all other color.

Top bar:

- [ ] Plain text only, with no pills or boxes: the app name at the top left, then the turn count, then the phases.
- [ ] No format label in the top bar.
- [ ] Phases shown as plain words: Beginning, Main 1, Combat, Main 2, Ending.
- [ ] The current phase is highlighted.
- [ ] A phase that has steps opens in place while it is the current phase and shows its steps.
      Beginning opens to Untap, Upkeep, Draw.
      Combat opens to Beginning of combat, Attackers, Blockers, Damage, End of combat.
      Ending opens to End step, Cleanup.
      Main phases never open.
- [ ] Point of view is a dropdown listing every seat plus Sandbox.

Battlefield:

- [ ] Each player's battlefield has two rows.
      The row nearest the middle of the table holds creatures.
      The row nearest the player's edge holds lands aligned left and noncreature permanents aligned right.
- [ ] The rows carry no text labels, because the card types make each area obvious.
- [ ] Identical permanents render as one pile with a count.
- [ ] A permanent that something refers to (a target, an attachment) leaves its pile and sits alone.

Stack:

- [ ] Identical stack objects render as one entry with a count.
- [ ] No text labels mark targets on the battlefield.
- [ ] Hovering a stack entry draws an arrow from its source to the entry, when the source is still on the battlefield.
- [ ] Hovering a stack entry draws an arrow from the entry to its target, or one arrow to each target when there are several.
- [ ] Source arrows use the accent blue and target arrows use red, and the source and targets are outlined while the arrows show.
- [ ] Stack entries never show the card zoom, on hover or on right-click.

Library and graveyard:

- [ ] Both are piles on the table that react to hover.
- [ ] The library shows card backs only.
- [ ] The graveyard shows its top card face up.
- [ ] Clicking the graveyard opens a view of every card in it.

Card zoom:

- [ ] Hovering or right-clicking a card in a hand, in a graveyard or on the battlefield shows a large version of it.
- [ ] The large version sits just to the left of the library and graveyard piles, with a small gap between them.
- [ ] When that spot would cover the card being looked at, the large version slides just to the left of that card instead.
      This fallback is a proposal and was not part of the review notes.
- [ ] The large version goes away when the pointer leaves the card or on a click anywhere else.
- [ ] Only actual cards in those three places zoom, never stack entries.

Hand and actions:

- [ ] The hand spans the same width as the battlefield.
- [ ] The only fixed action control is a Pass priority button at the bottom right of the page.
- [ ] Everything else is done by acting on cards directly: click a card in hand to cast it, click a permanent to use it.
- [ ] Choices that are not a card (how many from a pile, modes, trigger order) appear next to the thing they concern.
      This last point is a proposal and was not part of the review notes.

Motion:

- [ ] Tap is a quarter turn, draw slides from library to hand, attack pushes toward the defender.
- [ ] Cards moving between zones glide from the old place to the new one.
- [ ] A pile that grows keeps its place while the count ticks.
- [ ] All motion is off when the system asks for reduced motion.

## Phase 0 - Foundations

- [x] Download the Comprehensive Rules text into `docs/rules/` (local only).
- [x] Add `.gitignore` that keeps Wizards-owned material and caches out of git.
- [ ] Create the Cargo workspace with the crates listed above.
- [ ] Scaffold `apps/web` with strict TypeScript, lint and format.
- [ ] Add CI: `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, frontend lint, typecheck and tests.
- [ ] Add the CI content check from the content policy.
- [ ] Add a script that downloads the newest rules text and reports which rule numbers changed.
- [ ] Write a short README with how to run the server, the UI and the simulator.
- [ ] Read the Wizards Fan Content Policy and note what it requires before anything goes public.

Verify in the UI: the empty app shell loads from the local server and shows the engine version.

## Phase 1 - Card data and decks

- [ ] Read the Scryfall API docs for current rate limits, required headers and image guidelines.
      The docs site refused automated fetches during planning, so these facts are not yet verified.
- [ ] Build the bulk-data importer.
      Use `GET https://api.scryfall.com/bulk-data` to find the newest `oracle_cards`, `default_cards` and `rulings` files.
      As of 2026-11-16 these are gzipped JSON Lines files of 25.5 MB, 81.2 MB and 5.4 MB.
- [ ] Store the card database in the local cache directory, keyed by `oracle_id`, with a name index for deck import.
- [ ] Refresh the cache only when `updated_at` changes, and work fully offline when a cache exists.
- [ ] Add a rate-limited single-card API fallback for cards newer than the cached bulk file.
- [ ] Add a lazy image cache in the server so the UI only ever requests images from our own origin.
- [ ] Parse decklists: plain `4 Card Name`, Arena export with set and collector number, and Commander and Sideboard sections.
- [ ] Handle split, double-faced, adventure and other multi-face names on import.
- [ ] Save, list, rename, duplicate and delete decks as plain text files plus resolved card ids.
- [ ] Validate decks per format using a `Format` config and Scryfall `legalities`.
- [ ] Give every card a support status: implemented, partly implemented or unimplemented, with a reason.
      This is a permanent feature, because some cards (stickers, Attractions and similar) will never be covered.
- [ ] Flag unimplemented cards in every deck view, with a count per deck.
      Until the parser exists, every card reports unimplemented.
- [ ] UI: deck manager with paste box, validation report, card grid, Oracle text viewer and support flags.

Verify in the UI: paste a decklist, see every card image and Oracle text, and see unknown, illegal and unimplemented cards flagged.

## Phase 2 - Engine skeleton and counted state

- [ ] Implement `Qty`, the exact integer type used for every game quantity (rule 107.1).
- [ ] Implement counted groups: a group is one object state plus a `Qty`, and identical states always merge.
- [ ] Implement split and merge: acting on `n` members splits them off, changes them, and re-merges by state hash.
- [ ] Implement pinning: an object that something refers to (target, attachment, "that creature") becomes its own group.
- [ ] Implement zones (rule 400): counted multisets for unordered zones, run-length encoded sequences for ordered zones.
- [ ] Implement new-object-on-zone-change (rule 400.7) and last known information.
- [ ] Implement the decision protocol: the engine runs until it needs a choice, then returns one `DecisionRequest` with the legal options.
- [ ] Implement per-seat views that hide other players' hidden zones, plus a full-information view.
- [ ] Implement seeded RNG and the decision log.
- [ ] Define the replay file: format version, engine version, format config, decks by card id, seed and decision log.
- [ ] Implement exact replay from a replay file, viewable as any seat or with full information.
- [ ] Implement turn structure (rules 500-514) and priority (rule 117) for N players in APNAP order (rule 101.4).
- [ ] Implement game setup: shuffle, opening hands, London mulligan and the free multiplayer mulligan (rule 103.5).
- [ ] Generate TypeScript types from the Rust protocol types.
- [ ] UI: table per the Table UI spec, with top bar, two-row battlefields, library and graveyard piles, hand, card zoom and game log.
- [ ] UI: sandbox tools to create N tokens, move cards between zones, set life and rewind via replay.

Verify in the UI: run a 2 to 4 player game of draw, land and pass, switch point of view from the dropdown, and spawn 10^12 tokens with no slowdown.

## Phase 3 - Playable core

- [ ] Mana, mana pool, costs and payment (rules 106, 118, 601.2, 605).
- [ ] Casting spells, targets, the stack and resolution (rules 112, 115, 405, 601, 608).
- [ ] State-based actions as counted batch operations (rule 704).
- [ ] Counted events: every event carries a `Qty`, and triggers that fire per event become one counted trigger group.
- [ ] Combat with quantity-based declarations: "attack player B with 2,000 of these" (rules 506-511).
- [ ] Damage, life, counters and tokens (rules 111, 119, 120, 122).
- [ ] Evergreen keywords through the keyword registry (rule 702).
- [ ] Parser v0: type line, mana cost, keywords and the most common spell templates lowered to IR.
- [ ] Parse cache keyed by `oracle_id`, text hash and parser version.
- [ ] Support status now comes from the parser and the IR interpreter.
- [ ] Rules scenario test harness: a small script format that sets up a board, applies decisions and asserts the result.
- [ ] UI: cast, target, pay, attack and block by acting on cards, quantity picker for piles, and card movement animations.

Verify in the UI: play a full game between two simple creature and burn decks, including combat with stacked tokens.

## Phase 4 - Abilities and effects in depth

- [ ] Triggered abilities with counted triggers and player ordering (rule 603).
- [ ] Activated abilities and loyalty abilities (rules 602, 606).
- [ ] Static abilities and continuous effects with the full layer system, timestamps and dependencies (rules 611, 613).
- [ ] Characteristic caching so layers recompute only when something relevant changed.
- [ ] Replacement and prevention effects with affected-player ordering (rules 614-616).
- [ ] Copy effects and copiable values (rule 707).
- [ ] Auras, Equipment, Vehicles, planeswalkers, Sagas and battles.
- [ ] Modal spells, X costs, additional and alternative costs, cost reduction.
- [ ] Multi-face cards: split, double-faced, adventure, flip, prototype.
- [ ] Batch resolution: resolve K identical stack objects in one step when the result is provably the same as K single steps.
- [ ] Shortcuts and loops (rule 733): repeat a recorded sequence N times, with mandatory-loop draw detection (rule 104.4b).
- [ ] Coverage report: run the parser over every Oracle card and list coverage per format and the most common unparsed phrases.
- [ ] Override file for cards whose text cannot be parsed yet, with a tracked count that must trend down.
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
- [ ] Optional desktop packaging with Tauri around the same web UI.

Verify in the UI: two browsers on two machines play the same game with correct hidden information.

## Cross-cutting

- [ ] Snapshot tests for Oracle text to IR that read card text from the local cache and commit only card ids and IR.
- [ ] Rules scenario tests named by rule number.
- [ ] End-to-end browser tests for every UI flow, including screenshots.
- [ ] Reduced-motion support and keyboard control for every decision.
- [ ] Zero warnings policy for clippy, lint and tests, and no flaky tests.

## Risks

- Oracle text coverage is the long pole.
  Mitigation: coverage report, parser fallthrough diagnostics, visible support flags and a shrinking override file.
- Batch resolution can change outcomes if applied where single steps would differ.
  Mitigation: batch only effects proven order-independent, fall back to single steps, and fuzz batch against single-step results.
- The layer system and replacement effects are easy to get subtly wrong.
  Mitigation: scenario tests built from the rules examples and Scryfall rulings.
- Pinning can explode group counts when a huge group is targeted member by member.
  Mitigation: counted references, where one counted stack group refers to a counted set of members.
- Scryfall terms and rate limits may change.
  Mitigation: bulk files as the main source, strict caching and one client module.
- Wizards-owned material could slip into git through a fixture, a snapshot or a cache file.
  Mitigation: the content policy, `.gitignore` and the CI content check.

## References

- Scryfall API documentation: https://scryfall.com/docs/api
- Scryfall bulk data listing: https://api.scryfall.com/bulk-data
- Magic rules page: https://magic.wizards.com/en/rules
- Rules text source: https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt
