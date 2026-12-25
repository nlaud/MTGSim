# Feature map

Each file here is one feature of the app: what it shows, how a player reaches it, how a journey drives it, and what goes wrong.
Read the file of each feature a change touches before you write or run its journey.

## Baseline preconditions

- The journeys run against the built web app, served by an mtg-server for each worker, from port 7800 (see Launch in [../SKILL.md](../SKILL.md)).
- The cards are the invented cards of the fake Scryfall server, which most cost {0}, so a journey casts them without lands.
- Each journey seeds its own decks with `seedDeck` and starts its own game or run, so journey files do not depend on each other.
- The window is 1600x900 unless the journey sets another size.

## Driving conventions

- Act as a player: click cards and tiles, press Space to pass, hover controls. Call `sendDecision` only to set up a board fast, never for the step the evidence shows.
- Move the pointer away (`page.mouse.move(5, 5)`) before a screenshot of a state, so nothing in it looks hovered.
- Record a clip around the one action that animates. Set up everything before `clip` starts, since a change of seat or view during it shows in the GIF.
- Wait for the state, not for time: `expect(...).toBeVisible()`, `expect.poll(...)`, or the stack and log of `currentView`.
- `shot` and `hoverShot` wait for every animation that ends (a card flight, a dialog fade). Wait for the dialog or card to show before the capture, so its animation has started.
- Show a mechanic from start to finish with a video journey in `apps/web/verify/videos/`, one `film` for each mechanic (see Videos of a mechanic in [../SKILL.md](../SKILL.md)).

## Proof and skip reporting

A journey proves a feature when it passes and its captures show the change.
When a journey cannot run (no ffmpeg, a port in use, a missing card), say so in the pull request, with the reason, instead of leaving the evidence out.
A feature that a change does not touch needs no evidence.

## Feature entry contract

Each feature file has an H1 with the feature name and a short paragraph, then these four H2 sections:

- `Sub-features`: the UI states and controls of the feature, each one a thing to capture.
- `How to get to it (user POV)`: the clicks and keys a player uses to reach it.
- `Driving it with Playwright`: the journey file, the setup helpers, and the locators.
- `Gotchas`: what makes a journey flaky or a capture misleading.

## Features

- [App shell](app-shell.md): the top bar, the footer, the card data notice, and sounds.
- [Replay viewer](replay-viewer.md): the control bar at the bottom, its keys and tooltips, the progress bar, and the games list.
- [Start flows](start-flows.md): the New Game panel, the new run flow, the deck picker, More, the card data update overlay and the unsupported cards note.
- [Table and seats](table-and-seats.md): the New Game panel, opening hands, the table at 2, 3 and 4 seats, and window sizes.
- [Hand and zones](hand-and-zones.md): the hand, the second hand of cards from other zones (flashback, Adventure, command zone), the library and graveyard.
- [Permanents](permanents.md): tiles and piles, Auras and Equipment, planeswalkers, battles, Sagas, Vehicles, Classes.
- [Card faces](card-faces.md): face-down, transforming, modal double-faced, meld, mutate and copies.
- [Casting and mana](casting-and-mana.md): targets, mana payment, modes, X, and costs that sacrifice.
- [Picks on the table](picks.md): a target for each opponent, one permanent for an effect, a card name, creatures of a pile for a cost, the order of effects on combat damage, the color of a mana trigger, and Cancel during a payment.
- [Priority and turns](priority-and-turns.md): the pass control, auto pass and full control, the turn bar, loop shortcuts.
- [Commander](commander.md): the 4-seat Commander game, the command zone, the command zone choice, commander tax.
- [Designations](designations.md): monarch, initiative, day and night, player counters, emblems.
- [Sandbox](sandbox.md): the Sandbox view, tokens, moving cards, setting life, rewind.
- [Decks](decks.md): creating a deck, the decklist editor, its problems, the card viewer, duplicate and delete.
- [Simulations](simulations.md): starting a run of bot games, its progress, its statistics, its games, and the replay viewer.
- [Combat](combat.md): choosing attackers and blockers, the attack arrows, the combat damage charge.
- [Dungeons](dungeons.md): picking a dungeon, the dungeon badge and card, picking the next room.
- [Rooms](rooms.md): the two doors of a Room on the battlefield, and unlocking them.
- [Table dialogs](table-dialogs.md): the windows over the table for choices (coin, die, card targets, library order, trigger order, the Why inspector), and their focus.
- [Stack and triggers](stack-and-triggers.md): the stack panel, triggers, their targets, and the log.
- [Keyword actions](keyword-actions.md): beholding on the table and in the hand, the Goaded and Regen badges, Clue tokens, fight and exchange targets, doubling, the picks of proliferate, bolster, support, populate and amass, exerting an attacker, revealed cards, and the choices of vote, explore, clash, learn and manifest.
- [Keyword abilities](keyword-abilities.md): the keyword icons of a tile, protection, ward costs, and the keywords and Auras of a player.
- [Keywords that change how a card is cast](keyword-casting.md): cycling, kicker, multikicker, buyback and madness.
- [Combinations of mechanics](combinations.md): a commander cast in other ways, damage that a creature takes instead, an attacker that changes sides, piles that sacrifice their own members, a second Role, a copy of a planeswalker.
