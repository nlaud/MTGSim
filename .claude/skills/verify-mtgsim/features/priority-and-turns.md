# Priority and turns

The pass control under the side panel, auto pass and full control, the turn bar, and loop shortcuts.

## Sub-features

- The pass control: who has priority or who the game waits for, Pass priority with its Space key, and the mode switch.
- Auto pass: play passes by itself where the seat has nothing to do, as in MTG Arena. The turn bar shows each phase it passes.
- Full control, for each seat: the seat stops at every priority. Control+Shift toggles it.
- The view follows the seat that must decide, and the pass control names it. No outline marks the seat (`seeDecidingSeat` waits for a pending request of the viewed seat).
- The turn bar: the turn, the active seat, the phases and steps, the step now, day and night.
- Skipping a step: a seat may skip its draw step for an effect, asked in a dialog.
- Pass is disabled while a decision is on its way, so a second press cannot answer the same request twice.
- Loop shortcuts: a button by the piles that opens a panel. Record an iteration of a loop, repeat it a huge number of times, and the proposal that another player accepts or shortens.

## How to get to it (user POV)

1. In a game, press Space or click Pass priority to pass.
2. Click the mode switch, or press Control+Shift, to turn full control on for the seat on view.
3. Hover Loop shortcuts to open its panel.

## Driving it with Playwright

- Journey: `apps/web/verify/priority-and-turns.spec.ts`.
- The control: `div.pass`, `passButton(page)`, `.pass-mode` (with `aria-pressed`), `.pass-status`.
- The turn bar: `.second-bar`, the phase now `.second-bar .phase > .on`, the step now `.second-bar .steps .now`.
- Loop shortcuts: `getByRole('button', { name: 'Loop shortcuts' })` and `.loop-panel`. Cards: Synthetic Mirror Mage and Synthetic Restorer make a loop.
- The e2e checks: `e2e/table.spec.ts` (full control and auto pass), `e2e/follow_decision.spec.ts`, `e2e/step_skip.spec.ts`, `e2e/phase4_combo.spec.ts`.

## Gotchas

- Auto pass can move play on between two steps of a journey. Turn full control on (`takeSeat`) before the journey acts.
- `passUntil` changes the point of view to the seat that must answer. Switch back before a screenshot of the viewer.
