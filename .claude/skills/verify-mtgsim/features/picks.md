# Picks on the table

An effect, a cost or a rule asks for one or more permanents or effects, and the player answers with clicks on the table.

## Sub-features

- "For each opponent, up to one target": one creature of each opponent glows, a click takes it, Done leaves the other opponents out, and No target takes none.
- An effect that asks for one permanent of the controller (a creature that goes back to the hand, a creature that gets a counter): each legal one glows, and one click answers.
- A cost of more than one creature with a pile: the dialog asks how many of the pile, and stops at what the cost takes.
- A cost of one creature with a pile: one click on the pile, with no dialog.
- A card name: the search finds each face of a double-faced card, and a click on a name answers. The permanent shows the chosen name on up to two lines.
- The order of two effects on the same combat damage: the player who is hit clicks the effect that applies first, and one answer counts for every attacker that it changes in the same way.
- A triggered mana ability that asks for a color: the question comes at once, with nothing on the stack.
- Cancel during a payment, also after a mana ability drew a card: the spell goes back, and the drawn card and the mana stay.
- A tapped creature with an Aura or Equipment: the strip of the attached card stands free of the tile beside it.

## How to get to it (user POV)

Cast the spell, activate the ability or attack, and pass until the question comes.
The status text over the pass control says what to pick, and what can be picked glows.

## Driving it with Playwright

- Journey: `apps/web/verify/picks.spec.ts`. Its captures go in the `picks` folder.
- Films: `apps/web/verify/videos/picks.video.ts`.
- Wait for the question with `waitForRequest(page, '<request>')` or `passUntilRequest(page, '<request>')`: `chooseTargets`, `choosePermanent`, `chooseSacrifice`, `chooseReplacement`, `chooseColorChoice`.
- Cards: Synthetic Culling (a target for each opponent), Synthetic Homebody (return a creature), Synthetic Kindling (three counters), Synthetic Double Toll (sacrifice two creatures), Synthetic Censor (a creature card name), Synthetic Gauze and Synthetic Bruiser (less damage and double damage), Synthetic Glowcap (a mana trigger with a color), Synthetic Lens (a mana ability that draws), Synthetic Stag.
- The rules tests: `115.6`, `616.1`, `605.4a` and `734.1` in `tests/rules`.

## Gotchas

- The question goes to the player who must answer, and the view follows it. Call `switchPov` before a capture that must show the board of one seat.
- Two effects that give the same result in each order (two that prevent damage, two that double it) ask nothing.
- Creatures made with `createTokens` can attack on the same turn only after `takeSeat`, so the journey waits for the next turn.
