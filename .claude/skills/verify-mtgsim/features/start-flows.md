# Start flows

The panel that starts a game (the Table screen, `/`) and the flow that starts a run (the plus button of the Replays screen, `/replays`) share their components.
Both show the chosen decks as deck tiles, a deck picker, and More, whose fields open inside the same panel.

## Sub-features

- The deck tile: the face card of the deck (the first card of its list) with the deck name under it. A deck whose face card has no image shows its name on a placeholder.
- The plus tile (dashed border) opens the picker, and the deck picked takes the new seat. It is gone at the seat limit (4 seats in a game).
- The x at the top right of a tile removes the deck. It shows on hover and on keyboard focus, and always in a touch window.
- A click on a deck tile (not on its x) opens the picker to swap that deck, with the current deck marked.
- The deck picker: a dialog over the page, every deck as its face card with its name, under a heading for each format, sorted by name, scrolling. Escape and a click outside close it.
- The new game panel: two decks to start, Start Game (disabled with fewer than 2 decks), and More with the format (Match the decks by default) and the seed. No heading, no format sentence, no card counts.
- The new run flow: a page panel like the new game panel, with no heading. The same tiles with a bot select on each, Games next to Start run, and More with the name, the seats (Match the decks by default), the format, the seed and the replays to keep.
- The empty states: no saved deck shows "No saved decks" and a link to the Decks screen.
- The card data update overlay on every screen, for the download (a progress bar with the bytes) and the import (a moving bar): the page behind it is blurred and not clickable.
- The unsupported cards note on the Decks screen: shown only when a deck has cards that are not implemented or not planned.

## How to get to it (user POV)

1. Table: the panel shows at once when no game is open. Click the plus tile, pick a deck, and click Start Game.
2. Replays: click the plus button next to "Runs on this server". Add decks, set a bot on each, set Games, and click Start run.
3. Click More for the format, the seed and (in a run) the name, the seats and the replays to keep.

## Driving it with Playwright

- Journey: `apps/web/verify/start-flows.spec.ts`. Helpers for the e2e suite and the journeys: `apps/web/e2e/start_form.ts` (`fillStartForm`, `chooseDecks`, `addDeck`, `openMore`, `deckTiles`).
- Tiles: `getByRole('group', { name: 'Decks' })`, `Change <deck>`, `Remove <deck>`, `Add a deck`, and `Bot for <deck>` in a run. A deck that appears twice is `<deck> (1)` and `<deck> (2)`.
- Picker: `getByRole('dialog', { name: 'Choose a deck' })` with one button for each deck (named by the deck), and an `h4` for each format.
- More: `getByRole('button', { name: 'More' })`, then `getByLabel('Format')`, `getByLabel('Seed')`, and in a run `Run name`, `Seats`, `Replays`.
- The run flow: `getByRole('button', { name: 'New run' })` opens the panel at `/replays?new=run`, `getByRole('region', { name: 'New run' })`. Browser back returns to the runs list.
- The update overlay: route `**/api/cards/status` to an `updating` status with `progress.phase` `downloading` or `importing`.
- The journey routes `**/api/decks` to its own decks, so the picker looks the same whatever other journeys saved.

## Gotchas

- Face cards load through the image queue. Wait for `img.card-img.loaded` before a capture, or the tiles show the shimmer.
- The x of a tile has opacity 0 until the tile is hovered. Playwright still clicks it. Use `hoverShot` to capture it.
- The deck picker is the only dialog in both flows. The run flow is a page, so Escape does not leave it; browser back does.
