# Combat

The declare attackers and declare blockers steps, the arrows from attackers to what they attack, and the charge each attacker makes as it deals combat damage.

## Sub-features

- Declare attackers: every creature that can attack is outlined, and the attack button counts the picked attackers.
- A picked attacker moves forward and glows, with an arrow to the player it attacks.
- The hover state of a creature that can attack, and of the attack button.
- Declare blockers, as the defender: the creatures that can block are outlined, and the No blockers button.
- An attacker whose blocker died keeps no arrow to the player, because it stays blocked (`verify/table-wording.spec.ts`).
- The combat damage charge: the attacker moves over the boards toward what it damages, in front of every card, and its arrow stays on it the whole way.
- The charge as the attacker sees it (up the table) and as the defender sees it (down the table).
- The life total after damage, and the red number of each hit that rises from it (`verify/table-seats.spec.ts`: one hit, and three hits on two players).
  A life gain shows a green number (the Sandbox life edit).
- Attacking a planeswalker or a battle: a click on the attacker lists the player, the planeswalkers and the battles it may attack (see [permanents.md](permanents.md)).
- Bands: a picked attacker that can attack in a band has a Band button on its tile (`.band-chip`).
  A click on it opens the band: only the creatures that can join are outlined (`.attack-target`), a click on one adds it or takes it out, and a pile asks how many.
  Space (the Done button), Escape or a click beside the tiles closes the band, and a band that is not legal goes away.
  A creature taken out of the band still attacks.
  Declared bands show a badge with their number (`.badge-band`) to every seat, and no arrow goes to the player from a band that is blocked.
- The damage dialog names the side that divides: an attacker among its blockers, or a blocker among the band it blocks.
- Combat at 3 and 4 seats: an attacker picks which opponent it attacks, and each defender declares its own blockers.
- Damage assignment among blockers, trample, first strike and double strike.
- A combat damage trigger with a target "that player controls" at 3 seats: only the permanents of the damaged player glow, and the prompt names that seat.

## How to get to it (user POV)

1. Start a game with creatures that can attack: a creature with haste, or one that has been there since the start of the turn.
2. Pass with Space until the beginning of combat. The table asks for attackers.
3. Click each creature to attack with, then press Space or click Attack.
4. The defender sees No blockers, or clicks a creature and then the attacker it blocks.
5. Pass to the combat damage step. The charge plays.

## Driving it with Playwright

- Journey: `apps/web/verify/combat.spec.ts`. Attacks on a planeswalker or a battle at 3 seats are in `apps/web/verify/permanents.spec.ts`. Bands are in `apps/web/verify/banding.spec.ts`.
- Set up with `sendDecision(page, { action: 'createTokens', seat, definition, qty }, true)`: creature tokens with haste for both seats, so the defender has a board for the charge to pass over.
- Reach declare attackers with `takeSeat(page, me)` and `passUntil(page, (v) => v.step === 'declareAttackers')`.
- Attackers: `page.locator('.viewer-seat-area .bf-tile', { hasText: name })` has the class `legal-attacker`. The button is `getByRole('button', { name: /^Attack \(/ })`.
- Blockers: `switchPov(page, opp)`, then `getByRole('button', { name: 'No blockers' })`.
- Attacker view clip: give the attacker full control, so it stops in declare blockers after the defender answers; switch back to the attacker; then clip one click on Pass priority, until the defender's life changes.
- Defender view clip: no full control for either seat, show the defender, and clip the click on No blockers: every pass after it is automatic.
- Combat damage trigger: Synthetic Scrapper (`CARD.scrapper`) attacks one opponent at 3 seats; both opponents have Synthetic Crystal and Synthetic Blade. Pick the defender with `seatHeader(page, opp)`, pass until `combatDamage`, then wait for `window.__activeRequest?.kind === 'chooseTargets'`. Legal targets are `.seat[data-seat="N"] .bf-tile.target-legal`.

## Gotchas

- `passUntil` goes to the seat that must answer, and that change of view shows in a clip. Do every pass before the clip starts.
- A seat on full control stops at every step, also after attackers are declared. Pass to declare blockers before switching to the defender.
- The charge moves the tile with `left` and `top` on the main thread, not with a transform, so the arrow can follow it. A transform would run a frame ahead on the compositor, and the arrow would come off the creature.
- A row of the battlefield scrolls sideways and clips what leaves it. During the charge the row and its lane are lifted (`liftForCharge` in `combatAnimation.ts`), so the tile is drawn over the other boards.
- Check the GIF frame by frame (see Evidence in the skill): a gap of one frame between the arrow and the tile is easy to miss at full speed.
