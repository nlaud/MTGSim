# Simulations

A run is a simulation: bots play many games between the decks the player picks, and the server keeps the statistics and the replays.
The Replays screen (`/replays`) starts runs, lists them, shows the statistics of each, lists its games, and opens a game in the replay viewer.

## Sub-features

- The Replays screen: the runs on the server, the plus button that starts a run, and Open a replay file.
- The new run flow (see [start-flows.md](start-flows.md)): deck tiles (a deck added twice plays mirror games), the bot of each deck, Games next to Start run, and More with the name, the seats, the seed, the format and the replays to keep.
- The progress of a run that plays, and its row in the run list with its progress bar and Stop.
- A stopped run: the notice says how many games it played, and Delete asks first.
- The statistics of a finished run (journey `run-stats.spec.ts`): the figures, a pie of the win rates with a key, a stacked bar of the turn order with a key, and a matrix of the matchups.
  - The pie counts the 1st, 2nd or 3rd places of each deck (the Place choice has one option for each seat). Draws get a hatched slice of the 1st places.
  - Every deck has one color, from the Magic color it has the most of (see `deckColors.ts`). The key, the pie and the matrix labels use the same color.
  - Hovering a slice highlights its key entry, and hovering or focusing a key entry highlights its slice. The other slices and key entries dim to 0.45 opacity. Clicking either opens the Games tab for the deck.
  - Each key entry has the average place of the deck with its 95% interval: the number ("1.87 ± 0.12") and an error bar (dot at the mean, whisker for the interval, in the deck color) on one axis from 1st to the last place. The axis labels are under the key. The Draws entry has none. The average place does not change with the Place choice, and the column header next to it says Win rate or the chosen place.
  - A matrix tile (row deck R, column deck C) shows the win rate of R in the games where at least one opponent plays C, with its interval, on a red to green background centered on the fair share of a seat (1 / seats). A win is a sole first place. The diagonal is R in games where another seat plays R too (muted when there are none). The corner cell says which deck wins and which deck is present. Clicking a tile opens the Games tab for deck R with C as an opponent.
  - Hovering or focusing a matrix tile dims every tile outside its row and column, and every label but its row and column labels.
  - A run saved before the matrix counted wins this way (its `matrix.wins` is empty) shows muted tiles from the old pairwise records and a one-line note. The journey makes one by copying a run folder and dropping `wins` from its `summary.json`.
  - The decks have the names of the deck collection, not their slugs.
- The statistics in a narrow window (1024 wide): the charts stack, and a matrix that is too wide scrolls on its own.
- The width of the Replays screens: the run list, the Statistics and Games tabs and the game list of a replay file use the window width up to 2200 px.
- The games of a matchup, and the game list with its filters (winner, turn cap, turns) and pages.
- The replay viewer: the table of a game at each decision, Next decision, the seat to see from, the name of the last decision, and Take over here (see [replay-viewer.md](replay-viewer.md)).
- The end of a replay: the game over banner has Close (and Escape), not New game, so the final board can be seen.
- The run list with a long run name: the name wraps, and the other columns stay in view at 1024 wide.
- The link of a run that is gone: one message, with no tables, tabs or Delete.
- Renaming a run from its title, and deleting it from its page.
- A `.mtgpack` or `.json` replay file opened from the computer.

## How to get to it (user POV)

1. Click Replays in the top bar.
2. Click the plus button next to "Runs on this server". Add the decks, pick a bot for each, set the number of games, and click Start run. More holds the name, the seats, the seed, the format and the replays to keep.
3. The page shows the progress. When the run ends, it shows the Statistics tab.
4. Click a deck in the win rate key, a matchup tile, or the Games tab, to see the games. Click a game to open it.
5. Step through the game with Next decision. Use the browser's back button to return to the games.
6. Click All runs to see every run. Stop or delete a run from its row.

## Driving it with Playwright

- Journey: `apps/web/verify/simulations.spec.ts`.
- Setup: `syncCards(request)` and `seedDeck(request, name, text)` for each deck. Creature decks (`20 Synthetic Forest` and `20 Synthetic Bear` or `Synthetic Trampler`) attack, so the seats finish in different places.
- Flow: `getByRole('button', { name: 'New run' })` opens the panel `getByRole('region', { name: 'New run' })` at `/replays?new=run`. Pick decks with `chooseDecks` from `e2e/start_form.ts`. Fields by label: `Bot for <deck>`, `Games` (`exact: true`), and under More (`openMore`) `Run name`, `Seats`, `Seed`, `Format`, `Replays`.
- Progress: `getByRole('status', { name: 'Run progress' })`. Run rows: `tr[data-run="<name>"]`. Game rows: `tr[data-game]`.
- Statistics: the `Statistics` tab, and the regions `Win rates`, `Turn order` and `Matchups`. The pie has the `Place` choice, `.pie-slice` slices and `button.key-entry` entries. A matchup is a `button.matrix-tile` (`data-matchup="<row>|<column>"`).
- `verify/run-stats.spec.ts` starts its runs through `POST /api/runs` with decks of five colors, so it does not drive the new run flow.
- Viewer: `.replay-controls-bar`, `getByRole('button', { name: 'Next decision' })`, `.replay-step-info`, `.replay-perspective-select`.
- The e2e suite asserts the numbers and the filters (`e2e/run_start.spec.ts`, `e2e/replay_runs.spec.ts`, `e2e/replays.spec.ts`). The journey shows the screens.

## Gotchas

- A run of 12 games at 3 seats takes up to a minute in the e2e build. Wait for the Statistics tab with a long timeout, not for a time.
- To capture the progress, start a run with very many games and stop it. Delete each run at the end of the journey, with the `removeRun` helper: a run that plays refuses Delete until it stops.
- The statistics change with the cards and the bots. Look at the shape of the charts in the captures, not the numbers.
- Runs started before the server reported `deck_colors` have no color weights, so their decks are drawn in gray shades first.
- Delete asks with a browser confirm dialog. Accept it with `page.once('dialog', ...)` before the click.
