# Phase 7 - Every rule tested, every mechanic built

This document describes the Phase 7 program approved on 2026-11-30.

## Goal

The goal of Phase 7 is comprehensive rules coverage, mechanics support, and high card coverage.
Every rule number of the Comprehensive Rules in scope will have passing tests.
Every mechanic in the history of the game will be built, except those used only by cards not legal in any supported format.
Supported formats are Standard, Pioneer, Modern, Legacy, Vintage, Commander, Brawl, and Pauper.
Scryfall legalities decide which cards count ("legal" or "restricted" in at least one of these formats).
Card coverage will reach at least 50%, progressing to 80% or more of legal cards.
All tests use a readable, expressive scenario language.
New mechanics follow existing code patterns across IR, core engine, text grammar, and scenario suites.

## UI Rule

Interaction design follows the MTG Arena model.
Players click actual cards and permanents on the table rather than choosing from abstract menus or dialogs.
Board choices go through `apps/web/src/components/table/boardPick.ts`.
Cast-from-zone mechanics appear in the second hand of the table UI.
A dialog is used only for choices that have no physical tile or card on the table.

## Waves and Streams

Development is organized into five sequential waves.
Each wave corresponds to one pull request squash-merged into `main`.

### Wave 0: Foundations

A single stream establishes testing tools, coverage tracking, grammar splits, and engine modularization.
Wave 0 creates the baseline for parallel streams in later waves.

### Wave 1: Core Rules

Wave 1 is done.
Four parallel streams implement and test core rules sections.
Stream R1 covers rules 100-123 and 200-213.
Stream R2 covers rules 300-310, 400-406, 408, and 500-514.
Stream R3 covers rules 600-616.
Stream R4 covers rules 700, 703-729, 731-734, 800-802, 806, and 903.
Each stream works in dedicated engine and test modules to avoid merge conflicts.
Two more streams, F1 and F2, built the rules that needed work across sections.
The rules that waited for a mechanic were tested in Wave 2.

### Wave 2: Keywords

Wave 2 is done.
Every rule number in scope is tested, as `cargo xtask rules-coverage` shows.
13863 of the format-legal cards are supported, up from 7897.
Three parallel streams implement keyword actions and keyword abilities.
Stream K1 covers rule 701 (keyword actions).
Stream K2 covers rules 702.1-702.98.
Stream K3 covers rules 702.99 onwards.
Each keyword receives subrule tests, IR representations, dedicated engine logic, Oracle grammar, and table UI support.
Wave 2 also adds an exile pile for each player to the table, because many keywords use exile (suspend, foretell, plot).
Abilities that are activated from the hand become possible.
The four rooms of the Undercity that do nothing yet get their effects.
Wave 2 also adds the actions that look into a library: searching a library, looking at or revealing the top cards of a library, and choosing among those cards.
Many keywords and dungeon rooms use them, and the table gets a dialog for each of them.
Keyword logic lives in `crates/mtg-core/src/keywords/<name>.rs` and `crates/mtg-core/src/actions/<name>.rs`.
Wave 2 also makes the engine faster than before it, and `cargo xtask card-smoke` plays random groups of two or three cards.
[adding-mechanics.md](adding-mechanics.md) holds what the streams learned.

### Wave 3: Card Coverage

Four parallel streams own grammar modules to raise card coverage.
Each stream reads [adding-mechanics.md](adding-mechanics.md) first.
Stream C1 owns triggers and conditions (`trigger.rs`, `condition.rs`).
Stream C2 owns one-shot effects (`effect/`).
Stream C3 owns statics, costs, and replacement effects (`static_ability.rs`, `cost.rs`, `replacement.rs`).
Stream C4 owns object phrases, filters, and card layouts (`object_phrase.rs`, `layout.rs`).
The initial gate is 50% coverage of format-legal cards, advancing towards 80%.

### Wave 4: Hardening

Three parallel streams focus on validation and stability.
Stream H1 implements `mtg-sim fuzz` with invariant checks after every decision and minimized failure replays.
Stream H2 builds differential tests using invented cards and `cargo xtask rulings-scenarios` for Scryfall ruling skeletons.
Stream H3 establishes `cargo xtask release-check` and `docs/release-checklist.md`.

## File Ownership: Grammar (Wave 3)

The grammar in `crates/mtg-text/src/grammar/` is split by clause kind.
Each Wave 3 stream edits its own files and leaves the others alone.
Stream C1 owns `trigger.rs` (trigger conditions) and `condition.rs` (intervening if, "as long as" and other conditions).
Stream C2 owns the `effect/` folder (one-shot effects), with one file per verb family.
The verb families are `clause.rs` (the dispatch over verbs), `token.rs`, `counters.rs`, `mana.rs`, `pump.rs`, `grant.rs` and `subject.rs`.
A new verb family adds one file to `effect/` and one call in `effect/clause.rs`.
Stream C3 owns `static_ability.rs`, `cost.rs` and `replacement.rs`.
Stream C4 owns `object_phrase.rs` (noun phrases, filters and values) and `layout.rs` (sagas, classes, levelers, loyalty lines and the like).
`sentence.rs` holds only the dispatch from a line to its ability kind, and every stream may add one line there.
The keyword registry in `crates/mtg-text/src/registry/keywords/` has one file per keyword family.
A new keyword adds one line to one small family file.
A new family adds one file and one line to the table in `registry/keywords.rs`.
`cargo xtask parse-coverage --module <name>` shows the gaps one module owns.
The names are `trigger`, `condition`, `effect`, `static_ability`, `cost`, `replacement`, `object_phrase` and `layout`.
`mtg_text::grammar::clause_module` decides which module owns a failing clause.

## File Ownership: Engine and Table UI (Waves 1 and 2)

The engine in `crates/mtg-core/src/` is split so that each stream edits mostly its own files.
A stream adds new rules logic in a new file named after the rule or mechanic, and adds one line to the owning table or module list.
Stream R1 owns `draw.rs` (rule 121), `mulligan.rs` (rule 103.5, with the mulligan decisions and the mulligan stage of `Game::advance`), `targeting.rs` (filters and legal targets, rule 115), `mana_pool.rs` and `mana_payment.rs` (rule 106, with the decisions that pay mana and choose mana colors), `object.rs` and `direct.rs` (decisions that change the state directly, for setup and scenario tools).
Stream R2 owns `turn.rs`, `turn_steps.rs`, `priority.rs` (with the pass-priority decision), `land.rs` (rule 305, with the play-land decision), `combat.rs` (rules 506 to 511), `combat_decisions.rs` (the attacker, blocker and combat damage decisions) and `zone.rs`.
The turn loop belongs to R2: `Game::advance` in `game.rs` only checks for a pending request and then calls one `step_*` method of `turn_steps.rs` for the current step, and the cleanup discard decision lives in `turn_steps.rs` too.
Stream R3 owns `casting.rs` (the cast, cancel, target, mode, X, sacrifice and face decisions), `activation.rs` (the activate and crew decisions), `triggers.rs` (the trigger order decision), `replacement.rs` (the replacement choice decision), `layers.rs`, `continuous.rs` and `resolution.rs` (the ward, unless-cost and optional-effect decisions).
Stream R4 owns `sba.rs` (concede and the legend rule decision), `copy.rs` (the copy choice decision), `multiface.rs`, `attachments.rs`, `commander.rs` (the companion and command zone decisions), `loops.rs` and `batch.rs`.
`determinize.rs` and `invariants.rs` are shared, and a stream edits them only to add a check for its own rules.
`Game::apply` in `game.rs` is a short dispatch match with one line per decision, and each line calls an `apply_<decision>` method that the owning module defines.
A stream adds a new decision as a new `apply_*` method in its own file with one match arm in `game.rs`, and it adds a new turn step behavior as a method of `turn_steps.rs` with one arm in `Game::advance`.
Stream K1 owns `actions/`, one file per keyword action of rule 701.
`actions/mod.rs` holds the table `execute_action`, which maps an effect to the function that carries it out, so a new action adds one file, one `mod` line and one table line.
Streams K2 and K3 own `keywords/`, one file per keyword ability of rule 702.
K2 takes 702.1 to 702.98 and K3 takes 702.99 onward.
`keywords/mod.rs` is the registration table: one `mod` line and one `pub use` line per keyword.
The IR side of a new mechanic goes in `crates/mtg-ir`, the Oracle grammar goes in the grammar module of the previous section, and the tests go in `tests/rules/<section>/`.

The table UI in `apps/web/src/components/table/` follows the same rule.
A new mechanic adds new files and does not grow the large ones.
A choice of battlefield permanents is a click on the table and goes through `boardPick.ts`, with its tests in `boardPick.test.ts`.
A card that is cast from a zone other than the hand shows in the second hand, in `OutsideHandArea.tsx` and `outsideHand.ts`.
A choice that has no tile on the table gets its own `<Name>Dialog.tsx` with a `<Name>Dialog.test.tsx`, built on `TableDialog.tsx`, and it is mounted next to the other table dialogs.
Pure helper logic goes in a `<name>.ts` file next to a `<name>.test.ts`.
An animation goes in `<name>Animation.ts`.
A style for a new component goes in `table.css` under its own comment heading.

## Out of Scope

Certain rules and variants are out of scope for Phase 7.
Rules 311-315 (planes, phenomena, vanguards, schemes, conspiracies) are marked `out-of-scope` with reason `casual-variant`.
Rule 407 (ante) is marked `out-of-scope` with reason `no-legal-card`.
Rules 701.31-701.33 (planar and scheme actions) and 701.34b (Two-Headed Giant) are marked `out-of-scope` with reason `casual-variant`.
Rule 701.45 (assemble) is marked `out-of-scope` with reason `no-legal-card`: no format-legal card assembles a Contraption.
Rule 730 (subgames) is marked `out-of-scope` with reason `no-legal-card`.
Rules 803-805 and 807-811 (multiplayer variants) are marked `out-of-scope` with reason `casual-variant`.
Rules 901, 902, 904, and 905 are marked `out-of-scope` with reason `casual-variant`.
Rules addressing physical cards only (such as 203 illustration or 206 expansion symbol) are marked `out-of-scope` with reason `physical-only`.
Rules that only define terminology without gameplay mechanics are marked `definition`.

## Test Status Meanings

The rules manifest tracks the test status of every rule number.
Status `tested` means at least one `.rules` file tests the rule number and no tests for it are pending.
Status `pending` means a test exists for the rule number but at least one test is marked pending.
Status `untested` means the rule is in scope but does not yet have a test file.
Status `definition` means the rule defines a term or general principle with no independent observable effect.
Status `out-of-scope` means the rule is excluded from scope due to `no-legal-card`, `casual-variant`, or `physical-only`.
