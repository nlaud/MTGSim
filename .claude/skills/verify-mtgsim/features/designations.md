# Designations

What a player has beside cards: the monarch, the initiative, day and night, the city's blessing, player counters (poison, energy, experience), and emblems.

## Sub-features

- The monarch: a crown tag in the seat header.
- The speed of a player: the tag `.seat-tag.speed` (see [keyword-abilities.md](keyword-abilities.md)).
- The initiative: a tag in the seat header, and the seat moves into its dungeon (see [dungeons.md](dungeons.md)).
- Day and night: shown on the turn bar once the game has either.
- Player counters: poison (with the count to lose, such as 5/10), energy and experience badges in the seat header.
- An emblem in the command zone area of its seat. Its hover opens the zoom of the card that made it, with the note Emblem from that card.
- Sector and party designations, picked on the table (see [table-dialogs.md](table-dialogs.md)).

## How to get to it (user POV)

Cast the card that gives the designation and pass until it resolves.
The seat header or the turn bar shows it at once.

## Driving it with Playwright

- Journey: `apps/web/verify/designations.spec.ts`.
- Tags: `.seat-tag.monarch`, `.seat-tag.initiative`. Turn bar: `.second-bar .day-night`. Counters: `.counter-badge.counter-poison`, `.counter-energy`, `.counter-experience`. Emblem: `#seat-<i> .command-emblem`.
- Cards: Synthetic Crown (monarch), Synthetic Dayfall and Synthetic Nightfall, Synthetic Venom (poison, targets a player), Synthetic Beacon (energy and experience), Synthetic Pledge (emblem).
- The e2e checks: `e2e/m6_designations.spec.ts`, `e2e/initiative.spec.ts`, `e2e/opening_hand_and_counters.spec.ts`, `e2e/m1_choices.spec.ts`.

## Gotchas

- Venom targets a player: click the opponent's header (`#seat-<i> .who`) while the prompt asks.
- Wait for each spell to leave the stack before casting the next one, or the second cast is refused.
