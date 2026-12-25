# Replay viewer

The viewer shows a recorded game at each decision, from the view of one seat.
Its control bar sits at the bottom of the screen, where the footer is on other screens.

## Sub-features

- The bar: Previous and Next, the step text, the current decision, the progress bar with a line for each turn, the turn box, the perspective menu, and Take over here.
  It is one line at 1600 and 1024 wide.
- Previous and Next: a click steps one decision, Shift+click a phase, Ctrl+Shift+click a turn (Cmd counts as Ctrl).
  The Left and Right arrow keys do the same, with the same sound, and do nothing where the button is disabled.
  There are no First, Last or Back buttons, and no Home or End keys.
- The life numbers: stepping forward one decision plays the numbers of that step, as a live game does. Stepping back, a phase or turn jump, and the progress bar play none (`verify/table-replay-life.spec.ts`).
- The tooltips of the bar: the keys of Previous and Next, and one line for every other control.
  They are native `title` text, which a screenshot cannot show: the journey asserts the text.
- The progress bar: the line of a turn sits under the center of the dot when the replay is at the first step of that turn.
  A mouse click leaves no glow. A key press shows a ring on the dot only.
- The perspective: a replay opens from Seat 1. Full information is in the menu.
- Take over here: a live game opens at the step of the viewer. When the server refuses, the message stands over the table (`.replay-table-error`).
- A file with a card that the server does not know: the file picker says which card.
- No footer in the viewer or in a game on the table. The footer stays on the other screens.
- Browser back from the viewer returns to the games of the run, or to the file picker (or the games of an uploaded pack).
- The games list: the whole row opens the game (click, or Enter on the focused row), and the pager has its own edge under the rows.

## How to get to it (user POV)

1. Open Replays, open a run, click a game in the Games tab. Or choose a replay file.
2. Step with the arrow keys or the buttons. Drag or click the progress bar. Type a turn in the turn box and press Enter.
3. Use the browser's back button to leave.

## Driving it with Playwright

- Journey: `apps/web/verify/replay-controls.spec.ts`. Setup: `playReplay` of `e2e/replay_setup.ts` for a 2 seat and a 3 seat game, and `pack_replays` to make a run of 60 games in the server folder.
- Bar: `.replay-controls-bar`, buttons `Previous decision` and `Next decision`, `.replay-step-info strong` (the step), `.replay-scrubber`, `.replay-turn-mark`, `.replay-turn-input`, `.replay-perspective-select`.
- Click the table (`.table-field`) before a key press, so the focus is not in the progress bar or the turn box.
- Games list: `tr[data-game="<n>"]`, `.browser-table-wrap`, `.pager-count`.

## Gotchas

- The turn box and the perspective menu take the arrow keys themselves: the viewer ignores them there. The progress bar does not: the viewer steps with them.
- Playwright cannot capture native tooltips. Assert the `title` text instead.
- Zoom on the progress bar with `part` (the `.replay-scrubber-wrap`) to check the dot and the line.
