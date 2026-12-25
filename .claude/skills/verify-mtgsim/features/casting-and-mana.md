# Casting and mana

Casting a spell or activating an ability, from the click to the stack: targets, modes, X, costs, and paying the mana.

## Sub-features

- Choosing a target: legal targets glow on the board or on the seat headers, the prompt says what to pick and shows the rules text.
  A spell cast for its cleave cost shows the text without the words in brackets (`verify/table-wording.spec.ts`).
  The prompt names a spell on the stack ("a spell") and a card in the graveyard in the order a player reads it.
- Paying mana: the lands that can pay glow, the cost left shows in the pass control, with Auto pay and Cancel.
- Paying by hand: a click on a land taps it for the cost, and a click on a pile of lands taps one of them. Space pays with Auto pay.
- A cost with a Phyrexian symbol: one button for each symbol that can be paid with life, such as `Pay 2 life for {G/P}`, next to Auto pay (`verify/table-wording.spec.ts`).
  A click takes the symbol off the cost, and Cancel gives the life back.
- Cancel puts the spell back with nothing tapped. The Cancel button shows `Esc`, and Escape cancels too while no dialog is open.
- The stack entry of the spell, and its hover: arrows to its source and targets.
- Modes: the dialog says how many to choose, Confirm waits for a valid pick, and the stack entry names the modes.
- X: the dialog takes any number and reads it back. A value that is not a number cannot be confirmed.
- A cost that sacrifices or exiles: what can pay it glows on the table, a pile asks how many of it when the cost takes more than one, and the picked count shows on the tile.
- A cost to pay for another player's ability (ward, a tax), asked by a click on that permanent.
- A target for each opponent, and two targets from one pile.
- Dividing damage among targets, with plus and minus on the table.
- A refused action: the table says why and the game goes on.
- A land with two mana abilities, one of them granted by a card in the graveyard: a click on it opens the abilities dialog, and a mana ability of two colors asks which.

## How to get to it (user POV)

1. Click a castable card in the hand, or a permanent with an ability.
2. Click the targets that glow, or answer the dialog.
3. Pay with Auto pay or Space, or click lands one by one.
4. The spell goes on the stack. Pass to resolve it.

## Driving it with Playwright

- Journey: `apps/web/verify/casting-and-mana.spec.ts`.
- Targets: `.other-seats .who.target-legal` (a player), `.bf-tile.target-legal` (a permanent). Rules text: `getByLabel('Rules text')`. Prompt: `.pass-status`.
- Payment: `getByRole('button', { name: 'Auto pay' })`, a land tile to click, `Cancel`.
- Dialogs: `Modes: <card>`, `Choose X: <card>`, `Sacrifice <card>`, `Abilities: <card>` (buttons `Mana ability: <text>`), `Choose a mana color`.
- Cards: Synthetic Flare ({R}, any target), Synthetic Charm (choose one), Synthetic Duet (choose two), Synthetic Surge (X), Synthetic Altar (sacrifice a creature), Synthetic Wayrock (in the graveyard, lands you control tap for {W} or {U}), Synthetic Mending ({W}).
- The e2e checks: `e2e/phase3_combat_spells.spec.ts`, `e2e/phase4_costs.spec.ts`, `e2e/exile_cost.spec.ts`, `e2e/block_cost.spec.ts`, `e2e/division.spec.ts`, `e2e/pile_targets.spec.ts`, `e2e/special_actions.spec.ts`, `e2e/refusal.spec.ts`.

## Gotchas

- A spell needs Main 1 and the seat on full control (`takeSeat`), or auto pass moves play on before the journey acts.
- Moving the pointer away before a screenshot matters most here: a hovered land and a land that glows look alike.
- A sent decision disables Pass until the next view comes, so a second press cannot answer the same request twice.
