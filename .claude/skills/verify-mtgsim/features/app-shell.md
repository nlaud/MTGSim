# App shell

What every screen shares: the top bar, the footer, the card data notice, and sounds.

## Sub-features

- The top bar: the links to Table, Decks and Replays, the turn bar slot of the Table screen, and the sound switch.
- The footer: the engine version, the date of the card data, Download card data, and Check for updates.
- The card data notice: before the first download, the Decks screen asks for the card data.
- Sounds: hover makes no sound, a click plays a tick, a confirm plays its own sound, and the switch mutes them.

## How to get to it (user POV)

1. Open the app. The top bar and the footer are on every screen.
2. On a new install, the Decks screen shows the notice. Click Download card data in the footer.
3. Click the speaker in the top bar to mute the sounds.

## Driving it with Playwright

- Journey: `apps/web/verify/app-shell.spec.ts`. It must run before any journey that downloads the card data, so it skips itself when the data is there. A full run plays it first, since the files run in name order.
- Notice: `getByRole('region', { name: 'Card data required notice' })`. Footer: `footer.footer`. Navigation: `getByRole('navigation', { name: 'Main navigation' })`. Sound: `getByRole('button', { name: /mute sounds/i })`.
- The e2e checks: `e2e/shell.spec.ts`, `e2e/deck_manager.spec.ts` (first run), `e2e/sounds.spec.ts`.

## Gotchas

- Each verify run starts with an empty cache folder, so the card data is missing at its start.
- The sound setting is per browser. Each test has its own browser context, so it does not carry over.
