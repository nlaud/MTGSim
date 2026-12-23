# Dungeons

Venturing into the dungeon: the dialog to pick a dungeon, the small dungeon badge in the seat header, the large dungeon card, and picking the next room on the card.

## Sub-features

- The dungeon pick dialog, as it opens after a pass with Space: no card is outlined or focused.
- The hover state of a dungeon card in the pick dialog.
- The dungeon badge in the seat header, with the venture marker on its room.
- The hover zoom of the badge: the large card.
- Picking the next room (the second venture into a dungeon with a fork): the large card opens with the rooms the marker can go to outlined.
- The hover state of a room the marker can go to.
- Where the card opens: up from the viewer's seat at 2 seats, and to the left of the badge at the right end of the seat bar at 3 and 4 seats. It is in front of the table and the log, and nothing covers a room.

## How to get to it (user POV)

1. Cast a creature with "when it enters, venture into the dungeon".
2. Pass with Space until its trigger resolves. The first venture of a game opens the pick dialog: click a dungeon.
3. Cast a second one and pass until its trigger resolves. When the room has a fork, the large card opens and the status says "Choose the next room of the dungeon". Click a room.

## Driving it with Playwright

- Journey: `apps/web/verify/dungeon.spec.ts`.
- Journey: `apps/web/verify/library_actions.spec.ts` also verifies entering a dungeon room (`Synthetic Vault`) whose room ability scries and opens the `Scry 2` dialog.
- Cards: `CARD.delver` (Synthetic Delver, ventures as it enters) and `CARD.warren` (Synthetic Warren, a dungeon with a fork after its first room). A deck with the dungeon in its sideboard ventures into it without the pick dialog. A deck without one gets the dialog with every dungeon.
- Pass with `page.keyboard.press('Space')`, as a player does. A mouse pass hides focus bugs, since the browser shows the focus ring only after a key.
- Dialog: `getByRole('dialog', { name: 'Venture into the dungeon' })`. Assert `dialog.locator(':focus-visible')` has a count of 0.
- Badge: `.viewer-seat-area .dungeon-badge`, its `aria-label` names the dungeon and the marker's room. Zoom: `.zoom-wrap .dungeon-face`.
- Room pick: `.viewer-seat-area .dungeon-card`, rooms are buttons named after the room.
- At 3 and 4 seats, check that `document.elementFromPoint` at the middle of each room is inside `.dungeon-card`.

## Gotchas

- The first venture of a game asks for a dungeon, so a journey for the room pick needs two ventures.
- The large card of the viewer opens upward. With 3 or more seats the header is compact and the dungeon sits at its right end, next to the log, so the card must open to the left.
- The real dungeons (Lost Mine of Phandelver, Undercity) are larger than the invented ones. To see one, run a journey in `verify/real` with `VERIFY_REAL_CARDS=1`, and keep that evidence on this computer.
