# Sandbox

The Sandbox point of view sees every hand and adds tools to set up a board: create tokens, move cards between zones, set a life total, and rewind the game.

## Sub-features

- The Sandbox view: every hand face up, and the Sandbox panel.
- Create tokens: name, creature with power and toughness, seat, and any quantity (a trillion tokens share one tile).
- The move form: a click on a card in the Sandbox view moves a quantity of it to another zone. Escape or Cancel closes it.
- Setting a life total in place: a click on it makes it a field with Set.
- Rewind: a slider back to an earlier decision. Rewinding starts a new game at that decision.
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
- The e2e checks: `e2e/table.spec.ts` (Sandbox test), `e2e/m6_designations.spec.ts` (restart).

## Gotchas

- The Sandbox commands answer on the full view's socket. Wait for the view that shows the change (`moveCard` polls for it).
- Sandbox commands do not answer the request of the game, so a seat's next answer still counts after them.
- Rewind changes the game in the address. A journey that rewinds cannot go on with the same game.
