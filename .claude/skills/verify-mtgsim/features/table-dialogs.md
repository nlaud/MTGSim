# Table dialogs

The small windows over the table for a choice that needs more than a click on the board: picking a card, a face, a mode, a pile, a dungeon, a number.
They share `TableDialog`, which sets their focus, Escape and Tab behavior.

## Sub-features

- A dialog as it opens: nothing in it looks hovered, picked or focused, also when a key (Space) opened it.
- The hover state of each card or option in it.
- The selected state of a card or option, and the Confirm button that it enables.
- A dialog with a field to type in (a number, a name to search) opens with the caret in that field.
  When the first control is disabled (Confirm before a pick), the focus goes to the dialog itself, so the keys still work.
- Space presses the main button of the dialog. Escape closes a dialog that can be cancelled, also after a click outside it moved the focus.
- Tab moves through the dialog and stays in it.
- The coin call (Heads or Tails), and the result of a coin flip or a die roll.
- A card target dialog, for a target in a zone the table does not show (a library, a graveyard).
- Arranging library cards: one row of face-up cards, the highest card first, each with its place on a badge.
  A card moves with a drag or with Alt and an arrow key, and the others make room.
  A card held at the edge of a row that does not fit scrolls the row.
  Scry, surveil and fateseal have a divider between the top and the other side, Top and Bottom or Graveyard buttons, and bulk buttons.
  Cards that go back "in any order", on top or on the bottom, and cards put on the library together have no divider.
- The offer to shuffle after cards went back on top.
- Choosing cards from a library (search library, look at top): face-up cards in a row, optional name filter when more than 7 cards are shown, click to select, live chosen count, and a Fail to find or Confirm button.
- The order of triggers, when two or more trigger at the same time.
- The Why inspector: the pinned zoom of a permanent has a Why button that lists the effects that change it, by layer.
  Each step names what it changes in plain words (Power and toughness, Abilities, Types), and the arrow keys, Home and End move between its tabs.
- Other dialogs with their own feature: Choose face ([card-faces.md](card-faces.md)), modes and X ([casting-and-mana.md](casting-and-mana.md)), the dungeon pick ([dungeons.md](dungeons.md)), the command zone choice ([commander.md](commander.md)).

## How to get to it (user POV)

Each dialog opens when the game asks the question: cast a split card or a Room (Choose face), venture for the first time (pick a dungeon), a spell with modes, an X spell, and others.
A pass with Space often opens one, since the question comes when the spell or trigger resolves.

## Driving it with Playwright

- Find the dialog by its title: `page.getByRole('dialog', { name: '<title>' })`.
- Open it with `page.keyboard.press('Space')` when a pass opens it, then assert `dialog.locator(':focus-visible')` has a count of 0.
- Capture the dialog alone with the `part` argument of `shot`, and the hover state of a card with `hoverShot(page, feature, name, caption, card, dialog)`.
- Journey: `apps/web/verify/choices.spec.ts` (coin, die, the Why inspector, card target, library order, trigger order). Its captures go in the `table-dialogs` folder.
- Journey: `apps/web/verify/library_actions.spec.ts` (Scry 2 dialog, Search the library dialog, an Aura from the library that asks for its creature on the table, and entering a dungeon room that scries). Its captures go in the `library-actions` folder.
- Cards: Synthetic Coin Call and Synthetic Die Cast, Synthetic Anthem (for the Why inspector), Synthetic Reshelf (library order), Synthetic Raider and Synthetic Vanguard (two triggers at once).
- The Why inspector: right click a tile to pin its zoom, then `getByRole('button', { name: 'Why?' })`.
- The dungeon pick journey in `verify/dungeon.spec.ts` and the Choose face step in `verify/room.spec.ts` are examples.
- The e2e checks: `e2e/m1_choices.spec.ts`, `e2e/m2_dice.spec.ts`, `e2e/phase4_abilities.spec.ts` (the Why inspector), `e2e/trigger_order_text.spec.ts`, `e2e/library_order.spec.ts`.

## Gotchas

- A dialog focuses the control marked `data-autofocus`, else its first text field, else the window itself. Never mark the first card or option of a choice: after a key, Chromium draws the focus ring on it, and it looks picked.
- Chromium shows `:focus-visible` after any key, also for focus that a script moved. A journey that passes with the mouse does not show it.
- A dialog can come a moment after the pass that causes it. Wait for it with `expect(dialog).toBeVisible()`.
