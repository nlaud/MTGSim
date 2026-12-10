# Sandbox

The Sandbox point of view sees every hand and adds tools to set up a board: create tokens, move cards between zones, set a life total, and rewind the game.

## Sub-features

- The Sandbox view: every hand face up, and the Sandbox panel.
- Create tokens: name, creature with power and toughness, seat, and any quantity.
  A trillion tokens share one tile, and its count is short (`x1T`), with the full number in its tooltip.
- A token count that is not a whole number of 1 or more (`1.5`, `0`, `abc`) says what is wrong under the field and makes nothing.
- The move form: a click on a card in the Sandbox view moves a quantity of it to another zone. Escape or Cancel closes it.
- A move count above the pile, or not a whole number, keeps the form open and says what is wrong (`There are only 2.`).
- Setting a life total in place: a click on it makes it a field with Set.
- Rewind: a slider back to an earlier decision. Rewinding starts a new game at that decision, still in the Sandbox view.
- 4 seats in the Sandbox view: each opponent has a row of hand cards above its lanes, and the cards of its lanes still fit (at 1280 by 720 and at 1600 by 900).
- Restart: an effect that restarts the game sends every seat back to the opening hands.

## How to get to it (user POV)

1. In a game, pick Sandbox in the point of view menu.
2. Use the panel to create tokens, or click a card or a life total.
3. Drag the rewind slider, or press Home on it, to go back.

## Driving it with Playwright

- Journey: `apps/web/verify/sandbox.spec.ts`.
- `startSandboxGame(page, decks, { needs })` leaves the page in the Sandbox view.
- Panel: `.sandbox-panel`, the token fields `#token-name`, `#token-p`, `#token-t`, `#token-seat`, `#token-qty`, and `Create tokens`. The helpers `makeTokens` and `moveCard` drive it.
- Move form: `.move-popover`, `#move-qty`, `#move-zone`. Life: `getByRole('textbox', { name: /set life/i })`. Rewind: `getByRole('slider', { name: /rewind/i })`.
- The count errors: `#token-qty-error` and `#move-qty-error`.
- The slider has no ARIA value. Read the decision count from `.sandbox-rewind .sandbox-section-title` (`Rewind (13 / 13)`). ArrowLeft on the focused slider rewinds one decision.
- The e2e checks: `e2e/table.spec.ts` (Sandbox test), `e2e/m6_designations.spec.ts` (restart).

## Gotchas

- The Sandbox commands answer on the full view's socket. Wait for the view that shows the change (`moveCard` polls for it).
- Sandbox commands do not answer the request of the game, so a seat's next answer still counts after them.
- Rewind changes the game in the address. A journey that rewinds cannot go on with the same game.
