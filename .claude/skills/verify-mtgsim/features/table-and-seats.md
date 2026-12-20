# Table and seats

The Table screen (`/`): the New Game form, the opening hands, and the table with 2, 3 or 4 seats.
Each seat has a header (name, life, hand count, library and graveyard), a battlefield, and for the viewer a hand at the foot of the table.
The side panel holds the stack and the log, and the pass control sits under it.

## Sub-features

- The New Game panel (see [start-flows.md](start-flows.md)): a deck tile for each seat, the plus tile, the deck picker, Start Game, and More with the format and the seed.
- The opening hand: Keep and Mulligan next to the hand, and the place of the seat in the turn order.
- Opening-hand actions: a card that may start on the battlefield is clicked on the table, then Done.
- The table at 2 seats: the other seat across, the viewer at the foot.
- The table at 3 and 4 seats: the other seats side by side above the viewer, each smaller.
- The seat bar: the commander first as a small card, then the name and life, then the hand, then the library and graveyard.
  The hand of another seat is at most 7 small card backs in a light fan and "+N", with no word, a label and a tooltip of the count ("7 cards in hand"), never the cards.
  A back is a small card (5:7) with the look of the library pile. At 1024 wide with 4 seats the backs overlap more instead of shrinking.
  A seat with no commander shows nothing before its name.
  The bar is one row with the same height at every hand size, at 2, 3 and 4 seats, and at 1024 wide with 4 seats.
  No ring marks the seat that must decide: the point of view follows it, and the pass control names it.
- The life numbers: a large, outlined, red "-3" for each loss and green "+2" for each gain pops in at the life total, then moves away and fades in about a second, one for each source, staggered and side by side so none overlap (see [combat.md](combat.md)).
  A seat in the top half of the table sends them down into its battlefield, so they never cover the top bar. A seat in the bottom half sends them up.
- The change of point of view: the whole board cross-fades as one piece and the hand slides out and then in. No seat bar or pile glides across the table (`verify/table-seats.spec.ts`, `verify/mulligan.spec.ts`, `verify/table-and-seats.spec.ts`).
- The mulligan: the whole hand flies to the library and the new hand is drawn in, for each seat that took one (`verify/mulligan.spec.ts`).
- The menu of a seat: concede and the other actions on a seat.
- The point of view menu: each seat, or the Sandbox view that sees every hand.
- The controlled-player perspective button in the pass area: shown only while a seat controls another player, switching between that seat's own perspective and each controlled player's perspective.
- The turn bar: the turn, the active seat, the phases and steps, day and night.
- The stack and the log in the side panel.
- The game over banner.
- The layout at 1280 by 720, 1600 by 900 and 1920 by 1080: nothing scrolls, no seat overlaps another.
  At 3 and 4 seats the lanes keep every tile in view, also when the Sandbox view shows the hands of the other seats.

## How to get to it (user POV)

1. Click Table in the top bar. With no game, the New Game panel shows.
2. Pick the decks of the seats (the plus tile adds a seat, the x removes one), and click Start Game.
3. Each seat keeps or mulligans its hand. The point of view menu shows each seat in turn.
4. Play starts at the first stop: Seat 1 in Main 1.
5. When a seat controls another player's turn, click the perspective button in the pass area (`Switch to Seat N` / `Back to Seat M`) to switch between your own perspective and the controlled player's perspective.

## Driving it with Playwright

- Journeys: `apps/web/verify/table-and-seats.spec.ts` starts games from the form, as a player does.
  `verify/seat-bar.spec.ts` shows the seat bars with hands of 0, 4, 7 and 9 or more cards at 2, 3 and 4 seats and in Commander, at 1600 by 900 and 1024 by 768, with the hover of the commander and of the hand backs.
  `verify/table-seats.spec.ts` shows the life numbers, the seat switch from the menu, the stack hover and the chosen colors.
  `verify/mulligan.spec.ts` records the mulligan from both seats.
- The panel: `fillStartForm(page, [deck names], { seed, format })` from `e2e/start_form.ts`, then `Start Game`. See [start-flows.md](start-flows.md) for the locators.
- Keep: `getByRole('button', { name: 'Keep', exact: true })`, for each seat after `povSelect(page).selectOption(seat)`.
- Seats: `.viewer-seat-area`, `.other-seats .seat`, the header `.who`, the menu `getByRole('button', { name: /^Menu for Seat/ })`.
- The point of view: `povSelect(page)` and `switchPov(page, value)`, which waits for the view transition.
- Controlled perspective: `.pass-perspective` switches between the controlling seat and controlled seats (`CARD.reins` grants turn control).
- Sizes: `page.setViewportSize`, then a screenshot at each size.
- The seat bars: `.seat-header` (check `scrollWidth <= clientWidth` and a height of 49 for every other seat), `.hand-count` (its `aria-label` and `title` hold the count), `.hand-back`, `.hand-more`.
- A hand of 9 or more: the sandbox cannot move cards out of a library, so `verify/seat-bar.spec.ts` casts Synthetic Cache (draw five) for the first seat, then moves cards between a hand and exile with `moveObjects` to set the other hands.
- The e2e checks of the layout are in `e2e/table.spec.ts`, `e2e/multiplayer_layout.spec.ts` and `e2e/lane_layout.spec.ts`.

## Gotchas

- The seat bar must stay one row at 1024 wide with 4 seats: below 1100 wide the card backs and the commander cards are smaller (`@media (max-width: 1100px)`).
  A bar that wraps is 24 px taller, so compare the heights of the bars.
- A change of point of view plays a view transition: the `.table-field` is one named group (`board`) and the hand is another (`hand`). Wait for it to end (`switchPov` does) before a screenshot.
  Never name a seat or a seat bar: two names that swap places glide through the middle of the table.
- The `.pass-perspective` button is separate from `povSelect` and disappears as soon as the controlled turn ends.
- The New Game panel starts with the first two decks in the list. `fillStartForm` removes them and adds the decks the journey needs.
- With 3 and 4 seats the headers are compact (`.who`), and pop-ups that hang off a header need room to the left (see the dungeon card in [dungeons.md](dungeons.md)).
