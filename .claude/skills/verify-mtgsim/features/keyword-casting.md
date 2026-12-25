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
- A cast that an effect offers can be canceled while its cost is paid, and the question then comes back.
- Cascade: the exiled cards show as they are revealed, and a dialog offers the card that can be cast.
- Rebound: the spell waits face up in exile, and its trigger in the next upkeep of its owner asks to cast it.
- Retrace, unearth and scavenge: the card is in the second hand with the tag "Graveyard". The land for retrace is a pick in the hand.
- Reinforce is in the menu of the hand card.
- Improvise: artifacts glow while the cost is paid, and a click taps one and pays for {1}.
- Assist: the helper is a click on a seat, "Cast without help" is a button, and the helper then chooses an amount.
- Demonstrate: a dialog asks to copy the spell, and the opponent is a click on a seat.
- Spectacle is a second cost in the dialog "Cast <card>" once an opponent lost life.
- Jump-start, aftermath, escape, embalm, eternalize and encore: the card is in the second hand with the tag "Graveyard". The cards that escape exiles are picks from the graveyard.
- A milled or exiled card that an effect lets you play this turn, a land too: in the second hand with the tag of its zone until the turn ends.
- Foretell: the hand card has the tag "Foretell". The foretold card is in the second hand of its owner with the tag "Foretold", and other players see a face-down card in exile.
- A companion is in the second hand until {3} puts it into the hand.
- Dash, surge, awaken, emerge and bestow are costs in the dialog "Cast <card>", each with a line that says what follows. The stack entry has the name of the keyword as its note.
- Emerge: the creature to sacrifice is a click on the table, and its mana value is off the cost before the mana is paid.
- Awaken and bestow: the land or the creature is a click on the table.
- A bestowed card is under its creature, as every Aura is, and it is a creature again when that creature is gone.
- Escalate: the dialog of the modes says what each further mode costs, and it stops at the number of modes that can be paid.
- Fuse: the dialog offers each half and both. The fused spell has both names and the note "Fused".
- Casualty and bargain are additional costs, and what they sacrifice is a click on the table. The spell says "Casualty" or "Bargained" on the stack, and the casualty trigger that copies it is above it.
- Squad is a stepper in the additional costs dialog. The spell says "Squad x2", and its trigger makes that many copies of the creature.
- Blitz is a cost in the dialog "Cast <card>". The creature has haste, and its sacrifice is a trigger of the end step.
- Plot is in the menu of the hand card. The plotted card is in the second hand with the tag "Plotted", a click on it in the same turn says to wait, and on a later turn it glows and is cast without a payment.
- Disturb and More Than Meets the Eye put the back face on the stack. A card with disturb is in the second hand with the tag "Graveyard".
- Teamwork is an additional cost. The team is picked on the table with the button "Teamwork", and the status counts its power.
- Gift is an additional cost that names the gift. With more than one opponent, the one who gets it is a click on a seat. The stack entry says "Gift for Seat 3".
- Spree and tiered: the dialog of the modes says what each mode adds to the cost, and a mode that cannot be paid is disabled.
- Impending, warp, web-slinging, sneak and freerunning are costs in the dialog "Cast <card>". The creature that web-slinging, sneak or beam me up returns is a click on the table.
- A permanent cast for impending has the badge "Time 2" and is in the lane of the enchantments.
- Harmonize, mayhem and beam me up cast a card from the second hand with the tag "Graveyard". A warped card in exile is there too. Harmonize asks for a creature to tap, which lowers the cost.
- Paradigm: the spell goes to exile, and a trigger of each later main phase asks whether to cast a copy.
- The top card of the library is in the second hand with the tag "Library" while an effect lets its owner cast or plot it from there.
- Sticker kicker is an additional cost. The sticker is picked next, and "No sticker" pays the kicker without one. A name sticker then asks for its place in the name.
- A spell that asks to discard cards as an additional cost picks them in the hand, before the mana is paid.
- An effect discards cards while a permanent lets their owner keep them: the player picks the cards that go on top of the library, or presses "All to graveyard".
- Sectors: each creature gets a sector with clicks on the table, and "a sector of your choice" is a dialog with the three names.
- A card with flashback is in the second hand next to the hand (see [hand-and-zones.md](hand-and-zones.md)).

## How to get to it (user POV)

1. Click a card with cycling in your hand.
2. Cast a spell with kicker or buyback while you can pay the extra cost.
3. Discard a card with madness, and pass so its trigger resolves.

## Driving it with Playwright

- `verify/keyword-casting.spec.ts` has the first states. Replicate, gravestorm, split second, forecast, transfigure, evoke and prowl are in `verify/keyword-costs.spec.ts`. Suspend, champion, hideaway, delve, recover and ripple are in `verify/keyword-exile.spec.ts`. Overload, conspire, miracle, cascade, rebound, retrace, unearth, scavenge and reinforce are in `verify/keyword-recast.spec.ts`, with the cards 781 to 786 and 789 to 791 of `table_ui_cards.rs`.
- Improvise is in `verify/keyword-combatants.spec.ts`. Assist, demonstrate and spectacle are in `verify/keyword-together.spec.ts`. The cards used from the graveyard, foretell and the companion are in `verify/keyword-second-hand.spec.ts`. Their cards are 900 to 921.
- The library card, sectors, sticker kicker and the two discard choices are in `verify/rule-corners.spec.ts`. Their cards are 1105 to 1110 of `table_ui_cards.rs`.
- Dash, emerge, bestow, surge, awaken, escalate and fuse are in `verify/keyword-ways.spec.ts`. Its cards are 835 to 840 of `table_ui_cards.rs` and the split card `Synthetic Ebb // Synthetic Flow`.
- Casualty, bargain, squad, blitz, plot and disturb are in `verify/keyword-extra-costs.spec.ts`. Its cards are 922 to 925, 931 and 932 of `table_ui_cards.rs`.
- Teamwork is in `verify/keyword-crews.spec.ts`. Spree, tiered, paradigm and gift (three seats) are in `verify/keyword-modes-and-gifts.spec.ts`. Impending, warp, web-slinging, sneak, freerunning, harmonize, mayhem and beam me up are in `verify/keyword-more-ways.spec.ts`. Their cards are 1012 to 1024.
- Cards: `Synthetic Drifter` (cycling), `Synthetic Legate` (two kickers), `Synthetic Swarm` (multikicker), `Synthetic Refrain` (buyback), `Synthetic Feast` (a kicker that sacrifices), `Synthetic Frenzy` (madness), `Synthetic Fling` (discards).

## Gotchas

- A seat without full control passes on its own while split second stops all its cards. Call `takeSeat` for both seats first.
- The dialog does not open when no additional cost can be paid: put enough lands on the battlefield first.
- One creature that must be sacrificed is taken without a question, so give the seat two.
