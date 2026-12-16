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
- The seat header: name, life, hand count (the other seats show a count, never the cards), library and graveyard, the deciding seat outlined.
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

- Journey: `apps/web/verify/table-and-seats.spec.ts`. It starts games from the form, as a player does.
- The panel: `fillStartForm(page, [deck names], { seed, format })` from `e2e/start_form.ts`, then `Start Game`. See [start-flows.md](start-flows.md) for the locators.
- Keep: `getByRole('button', { name: 'Keep', exact: true })`, for each seat after `povSelect(page).selectOption(seat)`.
- Seats: `.viewer-seat-area`, `.other-seats .seat`, the header `.who`, the menu `getByRole('button', { name: /^Menu for Seat/ })`.
- The point of view: `povSelect(page)` and `switchPov(page, value)`, which waits for the view transition.
- Controlled perspective: `.pass-perspective` switches between the controlling seat and controlled seats (`CARD.reins` grants turn control).
- Sizes: `page.setViewportSize`, then a screenshot at each size.
- The e2e checks of the layout are in `e2e/table.spec.ts`, `e2e/multiplayer_layout.spec.ts` and `e2e/lane_layout.spec.ts`.

## Gotchas

- A change of point of view plays a view transition. Wait for it to end (`switchPov` does) before a screenshot.
- The `.pass-perspective` button is separate from `povSelect` and disappears as soon as the controlled turn ends.
- The New Game panel starts with the first two decks in the list. `fillStartForm` removes them and adds the decks the journey needs.
- With 3 and 4 seats the headers are compact (`.who`), and pop-ups that hang off a header need room to the left (see the dungeon card in [dungeons.md](dungeons.md)).
