# Keyword abilities

The keywords of rule 702 that a permanent or a player has, and the choices that they ask for.

## Sub-features

- Keyword icons: each keyword of a permanent is one icon at the bottom left of its tile (`.kw-icon[data-keyword]`), with a title that names it in full, such as "Protection from black, protection from red".
  Protection and hexproof from a color fill their icon with that color.
  More than six keywords end in a count of the others (`.kw-more`).
  A small tile shows three at most, above the power and toughness, and counts the others in `.kw-more-small`.
  A keyword with counters shows how many counters give it.
  A keyword with no icon of its own shows its initials.
- The hover notes of a tile name each keyword that an effect gave, with its quality or cost, and how long it lasts.
- A target that a keyword forbids (protection, hexproof, shroud) does not glow.
- The color of "protection from the color of your choice", asked as the spell resolves.
- Ward: the dialog and its button name the cost ("Sacrifice a creature", "Discard a card", "Pay 3 life"), and the payer then picks what the cost takes.
- Upkeep costs (cumulative upkeep, echo): the dialog and its button name the cost, already multiplied by the age counters.
  Age and fade counters are badges on the tile (`.badge-age`, `.badge-fade`), and an ability that removes a fade counter lowers its badge.
- Phasing: a phased-out permanent stays on the table of the seat that controlled it, faded with a dashed edge and a "Phased out" badge (`.bf-tile.phased-out`), and what is attached to it fades with it (`.bf-attach.phased-out`).
  It never glows as a choice, a click on it does nothing, and its zoom still opens.
- Amplify: as the creature enters, the cards of the hand that share a creature type are outlined and can be picked, and the button counts them ("Reveal 1", "Reveal none").
- Provoke and modular: the creature to call and the artifact creature for the counters are clicks on the table.
  "No blockers" is refused while a called creature can block.
- Splice: while a spell is cast, the cards of the hand that can be spliced are outlined, and the button counts them ("Splice 1", "Splice none"). The spell on the stack names each spliced card.
- Storm: the ability and each copy are entries of the stack, and a copy with a target asks for a new one.
- Entwine and offering are additional costs in the dialog of kicker, and the spell on the stack says "Entwined" or "Offering". The permanent to offer is a click on the table.
- Convoke: while the cost is paid, the creatures that can pay glow, and a click taps one and lowers the cost left. A creature with a mana ability opens a menu with both choices.
- Ninjutsu and transmute: the card in hand glows and opens the menu of its hand abilities. The unblocked attacker that ninjutsu returns is a click on the table. The one attacker that can go back is returned without a question.
- Morph: the badge of a face-down permanent names a cost that is not mana ("Turn up: discard a Spirit card"), and the card to discard or reveal is a click in the hand.
- Dredge: each draw that a card with dredge can replace asks "Dredge a card instead of drawing?" with the cards. The button says "Draw a card" or how many cards are milled.
- Haunt: the creature to haunt is a click on the table, and it then has the badge "Haunted" (`.badge-haunted`).
- Graft asks "Move a +1/+1 counter to <creature>?" when another creature enters.
- Vanishing counters are the badge "Time 3" on the tile.
- Poisonous adds to the poison counters at the seat.
- Aura swap: the Aura cards of the hand that can be swapped in are outlined, and the button says "Swap 1" or "Swap none".
- Fortify: the land is a click on the table, and the Fortification hangs under it.
- Champion: the dialog asks to exile another creature or to sacrifice the champion, and the creature is then a click on the table.
  Every "pay or sacrifice it" question names the sacrifice on its second button (echo, cumulative upkeep).
- Hideaway: the dialog of the top cards says "into exile face down", and only the player who may look sees the name in the exile list.
- Epic: a player who can cast no more spells has the tag "Casts no spells" (`.seat-tag.epic`), and the ability that copies the spell is on the stack in each of their upkeeps.
- Soulbond: a dialog asks to pair the creature, the partner is then a click on the table, and both creatures have the badge "Pair 1" (`.badge-pair`), with one number for each pair.
- Devour: any number of creatures are clicked on the table, with the buttons "Devour" and "Devour nothing".
- Unleash: a dialog asks for the counter as the creature enters.
- Umbra armor: with more than one Aura that can go, the Aura is a click in the pile under the creature.
- Level up: the badge "Level 1" counts the level counters, and the size and the icons are those of the level.
- Annihilator: the defending player clicks the permanents to sacrifice.
- Living weapon: the Equipment enters under its Germ token.
- Riot and fabricate ask as the creature enters: a dialog with the counters and with haste or the Servos.
- Mentor: the attacker with less power is a click on the table.
- Boast: the creature glows once it attacked, and it stops after the ability was used.
- Crew: the creatures are clicks on the table, and the button "Crew" works once their power is enough.
- Ascend: at ten permanents the seat has the tag "City's blessing" (`.seat-tag.citys-blessing`).
- Daybound and nightbound have a sun and a moon as icons. The permanent turns over with the designation of the turn bar, and a card with daybound enters with its back face up at night.
- Partner with: the player who may search is a click on a seat.
- Unearth: the returned creature has the badge "Unearthed" until it is exiled.
- Exploit: the creature to sacrifice is a click on the table, and the button "Don't exploit" declines.
- Tribute: a dialog asks the opponent for the counters as the creature enters.
- Renown: the creature has the badge "Renowned" and its counters after the first hit.
- Outlast: a click on the creature, and the stack entry says "Outlast".
- Extort: a dialog asks for the payment as each trigger resolves.
- Cipher: the creature to encode on is a click on the table, and "Don't encode" declines. The creature has the badge "Encoded", and its combat damage offers the free copy.
- Myriad: a dialog asks for each other opponent, and the tokens attack with an arrow to their player.
- Enlist: after the attack, the creature to tap is a click on the table, and "Don't enlist" declines.
- Backup: the target is a click on the table. Another creature gets the counters and the icons of the abilities.
- Reconfigure: the menu of the creature offers to attach it, the target is a click on the table, and the Equipment then hangs under the creature. Its menu offers to unattach it.
- Craft: the permanents to exile are clicks on the table, with the buttons "Exile" and "Use the graveyard". A dialog then offers the cards in the graveyard. The card comes back with its other face up.
- Training and decayed: the trigger on the stack says what it does. A decayed creature is sacrificed at end of combat.
- Toxic adds to the poison counters at the seat, next to the damage.
- Living metal: the Vehicle is a creature on the turn of its controller.
- Saddle works as crew does, with the button "Saddle". The Mount then has the badge "Saddled".
- Station: one creature is a click on the table, and the badge "Charge 3/6" counts to the number that makes the Spacecraft a creature.
- Exhaust and power-up: the creature glows until the ability was used once.
- Speed: the seat has the tag "Speed 1" to "Speed 3" and then "Max speed" (`.seat-tag.speed`), and the trigger that raises it is on the stack.
- Storied: at three objects of the story the seat has the tag "Enduring story" (`.seat-tag.enduring-story`).
- Mobilize, firebending, increment, offspring and job select: the trigger on the stack says what it does. The Warriors of mobilize enter tapped and attacking, and their sacrifice is a trigger of the end step.
- A keyword of a player (hexproof, protection, shroud) is a tag at the seat (`.seat-tag.keyword`).
- An Aura that enchants a player shows as a tag at that seat (`.seat-tag.enchanted`), and its own tile says which seat it is on.

## How to get to it (user POV)

1. Put a permanent with keywords on the battlefield and look at the bottom left of its tile.
2. Hover an icon for its full name, or the tile for its zoom and notes.
3. Target a creature with ward that an opponent controls.
4. Cast an Aura with enchant player and click a seat.

## Driving it with Playwright

- `verify/keyword-abilities.spec.ts` has most states. Phasing is in `verify/phasing.spec.ts`, and amplify, provoke, modular, sunburst, bushido and soulshift are in `verify/keyword-creatures.spec.ts`. Splice, storm, entwine, offering and convoke are in `verify/keyword-spells.spec.ts`. Ninjutsu, transmute, morph costs, dredge, haunt and epic are in `verify/keyword-zones.spec.ts`. Graft, vanishing, poisonous, aura swap and fortify are in `verify/keyword-counters.spec.ts`, and champion and hideaway are in `verify/keyword-exile.spec.ts`.
- Soulbond, devour, unleash, living weapon, level up, umbra armor, annihilator and the icons of exalted, battle cry, persist, undying, wither and infect are in `verify/keyword-partners.spec.ts`. Its cards are 779, 780 and 787 to 797 of `table_ui_cards.rs`.
- Riot, fabricate, mentor, boast, crew, ascend, daybound and the icons of afterlife and afflict are in `verify/keyword-combatants.spec.ts`, and partner with is in `verify/keyword-together.spec.ts`. Their cards are 902 to 906 and 917 to 920.
- Exploit, tribute, renown, outlast, extort, cipher, myriad (three seats) and the icons of evolve, extort, dethrone, prowess, ingest, skulk, melee and menace are in `verify/keyword-battle.spec.ts`. Its cards are 830 to 834, 841 and 842 of `table_ui_cards.rs`.
- Enlist, backup, reconfigure, training, toxic, craft, living metal and decayed are in `verify/keyword-gear-and-faces.spec.ts`. Its cards are 926 to 930, 933 and 934.
- Saddle, station and teamwork are in `verify/keyword-crews.spec.ts`, exhaust, power-up, speed and storied in `verify/keyword-once.spec.ts`, and mobilize, firebending, increment, offspring and job select in `verify/keyword-attackers.spec.ts`. Their cards are 1000 to 1011.
- `sendDecision` with `createTokens` takes keywords and abilities, so a token can have any keyword.
- Cards: `Synthetic Paragon` (protection, ward {2}), `Synthetic Wader` (islandwalk), `Synthetic Tyrant` and `Synthetic Haggler` (ward costs), `Synthetic Warding` (chosen color), `Synthetic Tithe` (cumulative upkeep), `Synthetic Rumor` (echo), `Synthetic Candle` (fading), `Synthetic Drifting Isle` (phasing), `Synthetic Hourglass` (phases out a target), `Synthetic Malison` (enchant player), `Synthetic Bulwark` (hexproof from red for a player).

## Gotchas

- Identical Auras or lands are one pile, and a choice with only one possible answer is not asked: give the umbra armor and annihilator scenes different permanents.
- Equip, enchant and flash get no icon: they say nothing about the permanent while it is on the battlefield.
