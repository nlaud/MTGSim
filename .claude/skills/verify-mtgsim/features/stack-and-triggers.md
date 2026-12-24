# Stack and triggers

The stack panel at the top of the side panel, the triggered abilities on it with their text and targets, and the log under it.

## Sub-features

- A spell or ability on the stack: its card art, its kind (Triggered, Activated), its text, and the seat that controls it.
- The hover zoom of a stack item: a spell shows its card, an ability shows the card of its source (a permanent, or the card of a spell), in the usual place (`verify/table-seats.spec.ts`).
- The trigger of a keyword ability says what it does, on the stack and in the order of triggers dialog, also for a token that has only the keyword (`verify/table-wording.spec.ts`).
- The log line of a countered spell names it.
- Choosing the target of a trigger: the legal targets glow on the board or on the seat headers, and a click picks one.
- The result when it resolves: what it made or changed shows on the board, and the log says what happened.
- The order of triggers dialog, when several trigger at once.

## How to get to it (user POV)

1. Cast a spell, or do what makes an ability trigger (a creature enters, a land is tapped for mana).
2. The item shows on the stack. When it needs a target, the status asks for it and the targets glow.
3. Pass with Space to resolve it.

## Driving it with Playwright

- Journeys that show it: `verify/casting-and-mana.spec.ts` (a spell on the stack and the hover of its entry), `verify/choices.spec.ts` (the order of triggers), `verify/dungeon.spec.ts` (a trigger that targets a player), `verify/hand-and-zones.spec.ts` (the stack note of a spell cast with flashback).
- Stack: `.stack-panel`, one item for each object, top first. Log: the `Game log` region.
- `currentView(page)` gives the stack and the log, to wait on them.
- A trigger that targets an opponent: the opponent's seat header has the class `target-legal`. Click it.
- `resolveStack` in `verify/dungeon.spec.ts` passes until the stack is empty.

## Gotchas

- A trigger whose target is a player puts that player in the effect: the effect must read the target (`Effect::target_spec` in `crates/mtg-ir/src/effect.rs`). If it does not, the trigger goes on the stack and does nothing when it resolves.
- Rules tests in `tests/rules/` prove what the engine does. The journey proves what the player sees.
- The log text comes from the engine. Check that it says what happened, in the words of the card.
