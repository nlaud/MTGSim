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

Four parallel streams implement and test core rules sections.
Stream R1 covers rules 100-123 and 200-213.
Stream R2 covers rules 300-310, 400-406, 408, and 500-514.
Stream R3 covers rules 600-616.
Stream R4 covers rules 700, 703-729, 731-734, 800-802, 806, and 903.
Each stream works in dedicated engine and test modules to avoid merge conflicts.

### Wave 2: Keywords

Three parallel streams implement keyword actions and keyword abilities.
Stream K1 covers rule 701 (keyword actions).
Stream K2 covers rules 702.1-702.98.
Stream K3 covers rules 702.99 onwards.
Each keyword receives subrule tests, IR representations, dedicated engine logic, Oracle grammar, and table UI support.
Keyword logic lives in `crates/mtg-core/src/keywords/<name>.rs` and `crates/mtg-core/src/actions/<name>.rs`.

### Wave 3: Card Coverage

Four parallel streams own grammar modules to raise card coverage.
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

## Out of Scope

Certain rules and variants are out of scope for Phase 7.
Rules 311-315 (planes, phenomena, vanguards, schemes, conspiracies) are marked `out-of-scope` with reason `casual-variant`.
Rule 407 (ante) is marked `out-of-scope` with reason `no-legal-card`.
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
