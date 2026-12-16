# Decks

The Decks screen (`/decks`) holds the player's decks: a collection on the left, and the open deck with its cards in piles, its problems and a card viewer.
A player creates a deck, types or pastes its decklist in the editor, names it, picks its format, and duplicates, exports or deletes it.

## Sub-features

- The deck collection, and Create new deck. A new deck is New Deck, then New Deck 2, New Deck 3.
- The empty editor: with no deck picked, it says to pick a deck or to make one with New deck.
- The decklist editor: a new deck opens it with the text box focused. It counts the problems while the player types.
- Save in the editor, a click outside it, and Escape: each one saves and closes the editor, and the Saved notice shows.
- The deck name: a heading that becomes a text box on a click. Enter keeps the new name, and the address changes to the new slug.
  A long name wraps, and at 700 pixels wide the header buttons wrap under it.
- The cards in piles: one image per copy up to four, and a count above four. Flags on the piles: Illegal, Unknown, Implemented, and circled colors such as `[WB]`.
- The problems list: too many copies, an unknown card, a banned card, too few cards. A line link opens the editor at that line.
  Counts read `1 card` and `2 cards`, and a long unknown card name wraps in the list and in its pile.
- The unsupported cards note: "X of Y not implemented, N not planned" in a warning note under the problems, only when the deck has such cards (see [start-flows.md](start-flows.md)).
- Look up on Scryfall, for a card that is not in the card data.
- The card viewer: the card that was clicked, its text mana cost and its support. Turn over turns a two-sided card with a flip.
- The format selection, which saves at once and changes the problems.
- Duplicate deck, Export decklist (a download), and Delete deck (a confirm dialog).
- The card data notice and the footer: Download card data and Check for updates. A run that syncs the cards first never shows the notice.

## How to get to it (user POV)

1. Click Decks in the top bar.
2. Click Create new deck. The editor opens. Type the decklist, then click Save.
3. Click the deck name to rename it. Press Enter.
4. Click Edit decklist to change the list. Click a line link in the problems to go to that line.
5. Click a pile to see its card in the viewer.
6. Use the buttons next to the deck name to duplicate, export or delete the deck.

## Driving it with Playwright

- Journey: `apps/web/verify/decks.spec.ts`. The first test creates and names the deck, and the second edits the same deck. Run them together.
- Setup: `syncCards(request)` in `beforeAll`, so the card data is there and the notice is gone.
- Editor: `getByRole('dialog', { name: 'Edit decklist' })` and its `getByRole('textbox', { name: 'Decklist input' })`.
- Buttons: `Create new deck`, `Edit decklist`, `Duplicate deck`, `Export decklist`, `Delete deck`, and the deck name as a button (`getByRole('button', { name: 'New Deck', exact: true })`).
- Piles: `getByRole('button', { name: '5 copies of Synthetic Bear' })`. Viewer: `.view`. Problems: `getByRole('list', { name: 'Deck problems' })`.
- Format: `getByRole('combobox', { name: 'Format selection' })`.
- Invented cards with a use here: Synthetic Bear, Synthetic Plains, Synthetic Banned Artifact (banned in Modern), Synthetic Day // Synthetic Night (two-sided), Synthetic Spires (circled colors), Synthetic Secret Single (only found by a Scryfall lookup).
- The e2e suite (`apps/web/e2e/deck_manager.spec.ts`) asserts the rules of each state. The journey shows them.

## Gotchas

- Delete deck asks with a browser confirm dialog. Accept it with `page.once('dialog', ...)` before the click.
- The flip of Turn over is a transition. Poll the transform of `.viewer-flipper` until it is turned before a screenshot.
- The problems need the card data: wait for the problem count in the editor, not for a time.
- The verify data folder is clean at the start of a run, but the decks of earlier journeys in the same run are in the collection.
