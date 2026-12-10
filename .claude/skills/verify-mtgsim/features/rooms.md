# Rooms

A Room on the battlefield shows its two halves over its art, the first door at the left and the second at the right.
A click on a locked half unlocks it, as in MTG Arena: there is no button or text over the card.

## Sub-features

- Casting a Room: the Choose face dialog picks the half to cast.
- A Room with one half locked: the locked half is dark with a lock.
- A locked half that the player can unlock now (sorcery speed and its mana cost) glows green, like anything else the player can use.
- The hover state of a half to unlock: it lightens, and its lock turns white and grows. Its tooltip says the cost.
- After a click: both halves open, and the tile shows the names of both halves.
- An effect that unlocks or locks a door of a Room with two choices: the halves to pick glow, and a click picks one.

## How to get to it (user POV)

1. Click a Room in the hand and pick the half to cast in the Choose face dialog.
2. Pass with Space until it resolves. The Room enters with that door unlocked.
3. In a main phase of your turn with an empty stack, the other half glows. Click it to unlock it.

## Driving it with Playwright

- Journey: `apps/web/verify/room.spec.ts`.
- Card: `CARD.room` (Synthetic Parlor // Synthetic Vault). Both halves cost {0} and have an unlock trigger.
- Cast: `clickHandCard(page, 'Synthetic Parlor')`, then the radio for the half and Confirm in the dialog.
- Tile: `.viewer-seat-area .bf-tile` with the Room's name. A half to click is `getByRole('button', { name: /^Unlock <door> for / })`. A locked half that cannot be unlocked now is `getByRole('img', { name: '<door>: locked' })`.
- After the click, wait for `.bf-door.locked` to have a count of 0, then resolve the trigger.

## Gotchas

- Wait for the spell on the stack (`.stack-panel`) before passing it: the view can come a moment after the click on Confirm.
- The halves follow the Room's art crop, which shows both halves side by side. The invented card has a plain picture, so check the art of a real Room in `verify/real` when the layout of the halves changes.
- Only the half that can be picked takes the click. A click anywhere else on the tile does what a click on the permanent does.
