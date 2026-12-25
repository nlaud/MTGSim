# Hand and zones

The viewer's hand, the second hand next to it, and the library and graveyard piles of each seat.
The second hand holds the cards the player can use from other zones: a flashback card in the graveyard, an Adventure in exile, a card exiled face down, a commander in the command zone, a graveyard ability.

## Sub-features

- The hand folded at the foot of the table, and open when the pointer comes over it.
- Playable and castable cards glow. A card that cannot be used says why when clicked (`Not enough mana`, `You already played a land this turn`, `You do not have priority`).
- The hover state of a hand card, and its zoom. A right click pins the zoom.
- Dragging a card to a new place in the hand, and Alt with an arrow key.
- A land played: it flies from the hand to its lane. A card drawn flies from the library.
- A shuffle: cards fan out of the library pile and go back in, and the log says who shuffled (`verify/table-wording.spec.ts`).
- The library pile, and a library with its top card revealed.
- The graveyard pile with its top card, its zoom on hover, and the list of its cards on a click.
- Each player's exile pile next to their graveyard at 2, 3 and 4 seats and in Commander, opening like the graveyard. Face-down exiled cards show as card backs and `Face-down card` to players who may not see them, and face up with `(face down)` to a viewer allowed to look.
- A hand card with an activated ability from the hand glows with an `Ability` badge and opens the card action dialog on click.
- The second hand, folded and open, with the zone of each card on it: Graveyard, Exile, Command.
- A card in the second hand that can be cast glows. One that cannot says why.
- A spell cast from the second hand: its stack entry has a note (Flashback, Adventure).
- A graveyard ability: an Activate button on the card in the second hand.
- A card that may be revealed when drawn, and the revealed card on the table.

## How to get to it (user POV)

1. Move the pointer over the foot of the table to open the hand. Click a card to play or cast it.
2. A spell with flashback goes to the graveyard when it resolves. The second hand shows it next to the hand.
3. An Adventure card cast as its Adventure goes to exile. The second hand offers its creature.
4. Click the graveyard pile to list its cards.

## Driving it with Playwright

- Journey: `apps/web/verify/hand-and-zones.spec.ts`.
- `openHand(page)` and `openHand(page, 'second')` (in `e2e/hand.ts`) open a hand the way a player does. `clickHandCard(page, name)` opens the hand and clicks a card.
- Hand cards: `.hand .hand-card[aria-label^="<name>"]`. The second hand: `getByRole('list', { name: 'Cards you can use from other zones' })`, and its cards by name, such as `/^Synthetic Flare, in Graveyard/`.
- Notice: `.table-notice`. Piles: `.viewer-seat-area .zones`, `.graveyard-zone .pile`. Graveyard list: `getByRole('dialog', { name: /graveyard list/i })`.
- Cards: `Synthetic Warden` (number 31, costs three, so it cannot be cast without lands), `Synthetic Flare` (flashback), `Synthetic Wanderer // Synthetic Detour` (Adventure).
- The e2e checks: `e2e/hand_blocked.spec.ts`, `e2e/outside_hand.spec.ts`, `e2e/outside_zones.spec.ts`, `e2e/graveyard_exile.spec.ts`, `e2e/play_flights.spec.ts`, `e2e/face_down_exile.spec.ts`.

## Gotchas

- The hand folds again after a card is played. Call `openHand` before each click in it.
- `moveCard` sets up zones with the Sandbox tools: switch to the Sandbox view first, then back with `takeSeat`.
- A hover capture of a hand card needs the whole table as its part, since the zoom shows away from the card.
