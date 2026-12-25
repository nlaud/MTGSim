# Adding a mechanic

This page is for whoever builds a keyword, a keyword action or a new wording of a card.
It says when a mechanic is done, and it holds the lessons of Phase 7 Wave 2, in which most errors were found by a second look.
[testing.md](testing.md) describes the rules tests and their steps.

## When a mechanic is done

- Every subrule has a test in `tests/rules/<section>/`, or `tests/rules/manifest.toml` says why it needs none.
- The IR is in `crates/mtg-ir`.
  The engine logic is in `crates/mtg-core/src/keywords/<name>.rs` for rule 702 or `crates/mtg-core/src/actions/<name>.rs` for rule 701, with one line in the table of that folder.
- The grammar in `crates/mtg-text` parses the way real cards word it.
  Check with `cargo xtask parse-coverage --sample "<pattern>"`.
- A player can use it in the web table, the way MTG Arena shows it, and a journey in `apps/web/verify/` proves it.
- `crates/mtg-core/src/support.rs` calls a card supported only when the engine and the table both handle it.
- `cargo xtask ir-lint --baseline snapshots/ir_lint_baseline.txt` and `cargo xtask card-smoke --seed 42` pass with the real cards of your local cache.

## Tests that prove something

- A test proves a rule only when it fails without the engine logic.
  Break the logic on purpose and see the test fail.
  When no test fails, first ask whether the code does anything.
- Take the expected result from the rules before you run the engine.
- Test with a second player, a second copy and a token, and with two identical permanents.
  Identical permanents are one pile, so an effect on one of them must split the pile, and an event for the whole pile must carry its size.
- Test each order rule with a second player as the active player, and each number at its limit.
- A step that asserts a state must be able to fail: check that the setup does not already give that state.
- `all pass` resolves the whole stack.
  Use `seat N passes priority` to act or look while a trigger is still on the stack.
- An "if" of a triggered ability is checked as it triggers and again as it resolves (rule 603.4).
  Test that a false "if" puts nothing on the stack.

## Grammar

- Add grammar only for wordings that real cards use, and never invent a wording to make a test pass.
- A grammar never swallows a clause that it cannot parse.
  The card then plays wrong and counts as supported.
- "Up to one" is part of the target.
  A grammar that skips it makes the target required.
- "It" in a trigger is the object that triggered it, not always the source of the ability.
- The tokenizer turns "this creature" into the self reference, so match that token.
- A change to the grammar changes `snapshots/ir_snapshot.json`.
  Refresh it with `cargo xtask ir-snapshot --update` in a commit of its own.

## Engine

- A target in the second slot of an effect must reach every place that collects targets.
  Use `targets_for_modes`, which knows both slots.
- A decision handler that asks a further question returns `DecisionOutcome::Handled`.
- An object that becomes an artifact creature keeps its other types and loses only its creature types.
  Use `SetCreatureType` (rule 205.1b).
- A keyword action that is a cost goes through `keyword_costs.rs`, and its dialog names the cost.
- A hidden card that a rule makes public goes through `reveal_object_state`.
- A keyword trigger needs a text in `keywords/stack_text.rs`, and a test fails when it has none.

## Speed

- A keyword costs a game nothing when no card of the game has it.
  Ask `Game::may_have_keyword(kind)` before a walk over permanents, cards or abilities.
- `compute_characteristics` returns a shared `Arc`, and `abilities_in_zone` borrows.
  Clone only the field that you keep.
- `get_card_def` copies a whole card.
  Use `with_card_def` to read one fact.
- A check for each offered action runs hundreds of times for each decision of a bot.
- `cargo run --release -p mtg-sim -- bench-check` has the budget.
  To compare two versions, run them in turns on one thread, and count the allocations too, because that count is the same on every computer.

## Table

- A choice of permanents is a click on the table through `boardPick.ts`, and a choice in the hand is a click in the hand.
  A dialog, built on `TableDialog.tsx`, is only for a choice with no tile on the table.
- Read the text of each prompt in the captures.
  A filter that the prompt cannot describe shows as nonsense.
- When an effect changes the types or the power and toughness of a permanent, its tile and its hover notes say so.
- Styles use the tokens of `tokens.css`.
  A CSS variable that does not exist drops the whole declaration with no warning.

## Generated files and content

- The files in `apps/web/src/generated` are right as the Rust tests write them.
  Commit them after a full `cargo nextest run --workspace`, and never format them.
- `cargo xtask content-check` compares whole sentences, so an invented card must not repeat a sentence that a real card prints.
  Read its exit code itself, because a pipe hides it.
