# Keywords that change how a card is cast

Cycling, kicker, buyback, flashback and madness: the abilities a player uses on a card in the hand, the graveyard or exile.

## What it shows

- Cycling is an ability of the card in hand: a click on the card opens the choice between casting and cycling, and the stack shows the cycling ability with the cycling trigger above it.
- The additional costs dialog (`.optional-costs-dialog`) lists each kicker or buyback cost with what it does, and totals the mana to pay.
  A cost that cannot be paid now is disabled, and a cost that would leave no mana for another one clears it.
  Multikicker is a stepper instead of a checkbox.
- A cost that takes an object (sacrifice a creature) is then picked on the table.
- The stack entry says how the spell was cast (`.stk-note`): `Kicked`, `Kicked 2 times`, `Buyback`, `Flashback`, `Madness`.
- Madness: the discarded card goes to exile, its trigger is on the stack, and its owner is asked whether to cast it for its madness cost.
- Replicate is a stepper in the additional costs dialog, and the spell on the stack says "Replicated 2 times".
- Evoke and prowl are a second cost in the dialog "Cast <card>", and the stack entry names the one that was paid.
- Delve asks which cards of the graveyard to exile before the mana is paid, and the cost left counts them.
- Split second: the spell on the stack has the note "Split second", and a click on a card says why it cannot be cast.
- Forecast and suspend are in the menu of the hand card, which has the badge "Ability" or "Suspend".
- A suspended card is in the second hand of its owner with the tag "Suspended: 3", its time counters. The exile list names the counters for every player.
- Ripple asks to reveal the top cards, and then asks for each card with the same name.
- Overload is a second cost in the dialog "Cast <card>", and the stack entry has the note "Overload".
- Conspire is an additional cost, and the creatures it taps are clicks on the table.
- Miracle: a dialog asks to reveal the card at the moment of the draw, every player sees the revealed card, and its trigger asks to cast it.
- Cascade: the exiled cards show as they are revealed, and a dialog offers the card that can be cast.
- Rebound: the spell waits face up in exile, and its trigger in the next upkeep of its owner asks to cast it.
- Retrace, unearth and scavenge: the card is in the second hand with the tag "Graveyard". The land for retrace is a pick in the hand.
- Reinforce is in the menu of the hand card.
- A card with flashback is in the second hand next to the hand (see [hand-and-zones.md](hand-and-zones.md)).

## How to get to it (user POV)

1. Click a card with cycling in your hand.
2. Cast a spell with kicker or buyback while you can pay the extra cost.
3. Discard a card with madness, and pass so its trigger resolves.

## Driving it with Playwright

- `verify/keyword-casting.spec.ts` has the first states. Replicate, gravestorm, split second, forecast, transfigure, evoke and prowl are in `verify/keyword-costs.spec.ts`. Suspend, champion, hideaway, delve, recover and ripple are in `verify/keyword-exile.spec.ts`. Overload, conspire, miracle, cascade, rebound, retrace, unearth, scavenge and reinforce are in `verify/keyword-recast.spec.ts`, with the cards 781 to 786 and 789 to 791 of `table_ui_cards.rs`.
- Cards: `Synthetic Drifter` (cycling), `Synthetic Legate` (two kickers), `Synthetic Swarm` (multikicker), `Synthetic Refrain` (buyback), `Synthetic Feast` (a kicker that sacrifices), `Synthetic Frenzy` (madness), `Synthetic Fling` (discards).

## Gotchas

- A seat without full control passes on its own while split second stops all its cards. Call `takeSeat` for both seats first.
- The dialog does not open when no additional cost can be paid: put enough lands on the battlefield first.
- One creature that must be sacrificed is taken without a question, so give the seat two.
