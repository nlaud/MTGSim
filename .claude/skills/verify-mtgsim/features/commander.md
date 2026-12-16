# Commander

A Commander game: 4 seats at 40 life, each with its commanders in a command zone by its header.

## Sub-features

- The New Game form in Commander: 4 seats and 40 life by default, and decks with commanders.
- The command zone of each seat, with its commanders, partners, a background, and emblems: small cards in front of the name and life in the seat bar, with the tax on the card and no caption.
  Partners overlap. A seat with no commander shows nothing there.
- The hover zoom of a commander in the command zone (`verify/seat-bar.spec.ts` hovers one in the other seats at 4 seats).
- Casting a commander from the second hand, where it shows as in Command.
- The command zone choice: a commander put into a graveyard or exile asks whether it goes back to the command zone, with Always for that seat.
- The commander tax badge (+2 for each earlier cast), and the cost of the next cast with the tax.
- Commander damage on the seat headers.
- Companion: a companion put into the hand.

## How to get to it (user POV)

1. In the New Game form, pick Commander as the format and a Commander deck for each seat.
2. Keep the hands. The commander is in the second hand, next to the hand.
3. Click it to cast it. When it dies, answer the command zone question.

## Driving it with Playwright

- Journey: `apps/web/verify/commander.spec.ts`.
- Decks: posted to `/api/decks` with `format: 'commander'` and a `Commander` section. The invented commanders are in `crates/fake-scryfall/src/commander_cards.rs`.
- Form: `fillStartForm(page, [deck names], { seed, format: 'commander' })` from `e2e/start_form.ts`.
- Command zone: `viewerSeat(page).locator('.seat-command-zone')`, `.command-card`, `.tax-badge`. Choice: `.command-zone-dialog`.
- The e2e check: `e2e/commander_game.spec.ts`, at 1280 by 800 and 1920 by 1080.

## Gotchas

- A 100 card deck draws lands for many turns. The journey puts the whole hand on the battlefield with the Sandbox tools, so the commander can be paid for.
- The command zone question goes to the owner. Switch to that seat to answer it.
