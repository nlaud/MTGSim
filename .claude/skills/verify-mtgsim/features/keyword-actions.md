# Keyword actions

The keyword actions of rule 701 as a player meets them on the table (701.2 through 701.72).
Transform and meld are in [card faces](card-faces.md), scry, surveil and search in [table dialogs](table-dialogs.md).

## Sub-features

- Behold: when a spell asks to behold, the matching permanents glow on the table, the hand rises, and the matching cards glow in it. The pass panel says what to click, with "Don't behold" for an optional behold and "Pay {N} instead" for behold or pay.
- Goad: a goaded creature has a Goaded badge, and its title names the seats that goaded it.
- Regenerate: a permanent with a regeneration shield has a Regen badge (Regen N for more than one shield).
- Investigate: the Clue token is a tile on the table, and a click on it activates its ability and asks for its {2} in the pass panel.
- Fight and exchange: each target is a click on the table. Only the legal creatures glow for each target, and the targets already chosen show in blue.
- Double: the doubled power and toughness show on the tile.
- Detain, monstrosity, and exert: the permanents show Detained, Monstrous, and Exerted badges, and the title of Exerted names the seats that exerted it.
- Exert as an attack choice: after the attack the attackers that can be exerted glow, and the pass panel offers Exert and "Don't exert".
- Proliferate: permanents and players with counters glow, each picked one turns blue, and Proliferate confirms. A pile asks how many of it, and starts with the whole pile.
- Bolster, populate, amass, and explore with several creatures: one click on a glowing permanent.
- Support: up to N targets on the table, with Done for fewer.
- Convert: the tile shows the other face.
- Revealed cards: each card that a player reveals shows on the left of the table for 4.5 seconds, to every seat and over a dialog.
- Explore: a land goes to the hand, any other card opens a dialog with Top and Graveyard.
- Clash: both revealed cards show, each player chooses Top or Bottom, and with several opponents a click on a seat chooses one.
- Vote: a dialog with a button for each option and the votes cast so far, and "Don't vote again" for an optional extra vote.
- Learn: a question for the discard, then one for the Lesson, which is revealed.
- Manifest: a face-down tile for everyone, and for its controller a "Turn up" badge with the cost.
- The Ring tempts you: with several creatures the Ring-bearer is one click on the table. It shows a Ring-bearer badge. The Ring emblem in the command zone shows its level, and its hover lists the unlocked abilities.
- Suspect and harness: affected permanents show Suspected and Harnessed badges.
- Heal: the damaged toughness on the tile goes back to its full value.
- Connive: with several creatures a click chooses the one that is first, then the hand asks for each discard.
- Recruit: the hand asks for a discard, and a nonland card brings a Soldier token.
- Blight: one click on a glowing creature. The pass panel says how many -1/-1 counters it gets.
- Endure, discover, forage, and villainous choice: a dialog has one button for each option.
- A cost that buys an effect ("you may collect evidence"): a dialog names the cost, with Pay and "Don't pay".
- Collect evidence and forage from the graveyard: the card picker shows the running total and disables its button until the cost is met.
- Waterbend: untapped artifacts and creatures glow, a click chooses each one, and Waterbend confirms, also with none chosen.
- Time travel: the permanents with time counters glow. A click adds a counter, a second click removes one, a third click changes nothing, and Confirm ends it. A pile asks for two numbers. Exiled cards come after that, in a dialog where a click does the same.
- Incubate: the Incubator token shows its counters, and a click activates its ability.
- Cloak: a face-down tile with the ward icon for every seat.
- Manifest dread: a dialog shows the two cards, and a click on one puts it face down.
- Airbend: the card is in the cards next to the hand of its owner, with an Exile label.
- Earthbend: the land shows its power and toughness while it is a creature.
- Empower Jace: the Jace token shows its loyalty. With two of them both glow for a click.
- Assimilate: the hover notes say which types the creature has now.
- Venture is in [dungeons](dungeons.md) and Attractions are in [permanents](permanents.md).

## How to get to it (user POV)

1. Start a game with the cards in the deck, and take your seat.
2. Click the spell in the hand (or the permanent on the table for an ability).
3. Click each target on the table, or click the card to behold on the table or in the hand.
4. Press Space to pass until the spell or ability resolves.

## Driving it with Playwright

- Journeys: `apps/web/verify/keyword-actions.spec.ts` (701.2 to 701.19), `keyword-actions-permanents.spec.ts` (badges and picks on the table), `keyword-actions-choices.spec.ts` (vote, explore, clash, learn, manifest), `keyword-action-costs.spec.ts` (collect evidence, waterbend, forage), `keyword-action-creatures.spec.ts` (suspect, harness, heal, connive, blight, endure, airbend, earthbend, empower Jace, assimilate), `keyword-action-cards.spec.ts` (discover, villainous choice, cloak, manifest dread, incubate, recruit), `the-ring.spec.ts`, and `time-travel.spec.ts`. Their captures go in folders of the same names.
- Cards: `CARD.wyrm`, `CARD.glimpse` (optional behold), `CARD.hatchling` (behold or pay {2}), `CARD.taunt` (goad), `CARD.troll` (regenerate), `CARD.sleuth` (investigate), `CARD.brawl` (fight), `CARD.swap` (exchange control), `CARD.bulk` (double).
- `startScene(page, deck, { hand, battlefield, graveyard, creatures })` in `apps/web/verify/scene.ts` starts a game with those cards in place and takes the seat. All its cards come from the opening hand, so name at most seven.
- Set up any other board with `moveCard`, then take the seat with `takeSeat` and act as a player.
- Locators: `.bf-tile .badge-goaded`, `.bf-tile .badge-regen`, `.hand .hand-card.target-legal`, the buttons "Don't behold" and "Pay {2} instead".
- Wait for `window.__activeRequest.kind` to be `chooseTargets` or `chooseBehold` before a click.

## Gotchas

- The behold prompt comes after the targets of the spell, so a spell with a target asks for it first.
- `resolveStack` may leave the view on another seat. Switch back with `switchPov` before a capture.
- A behold card on the stack is not in the hand any more, so a second copy in the hand is what glows there.
- A click returns before the spell or ability reaches the stack, so wait for the stack to fill before `resolveStack`, or it returns at once.
- The Sandbox cannot move a card out of a library.
- A part capture of the table cuts the top bar, so pass `page.locator('body')` for a hover that must show the whole table.
- A reveal shows for 4.5 seconds, so take its capture first.
- Clash and vote ask one seat after another with the same request kind, so wait for `window.__activeRequest.seat` to change.
