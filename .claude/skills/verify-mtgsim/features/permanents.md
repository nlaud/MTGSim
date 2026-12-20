# Permanents

The tiles of the battlefield: one tile for each pile of the same permanent, in lanes (creatures, other permanents, lands).
Each kind of permanent adds its own badges and actions to its tile.

## Sub-features

- A tile: art, name, power and toughness, tapped (turned), damage, counters, keywords.
- A pile: identical permanents share a tile, with a count in its corner. A pile splits when part of it taps or is picked.
  The count of a tapped pile sits in the top right corner of the turned card, clear of its name down the left side.
- The chosen colors of a tile: a land with circled colors (Synthetic Spires [WB]) and a permanent that chose a color as it entered (Synthetic Chameleon, Prism) show mana pips at the bottom left of the tile, spaced with a small gap like the symbols of a cost and never overlapping, with a tooltip that names the colors.
  A permanent that chose a word or a card name still shows its "Chosen" badge.
- The hover state of a tile: it lifts and its zoom opens. A permanent that can be used glows (`can-activate`).
- Lanes: creatures, other permanents and lands each keep one row, which scrolls sideways when full.
  Only a row whose tiles do not fit scrolls (`data-scrolls`). A row whose tiles fit does not clip them.
- Tapping and untapping: a tile turns a quarter turn. While it turns, the card shows whole and no scroll bar shows under its row.
- Auras and Equipment tucked under their creature. Hovering one outlines its host.
- Casting an Aura or equipping: the creatures that can take it glow, and the prompt says what to pick.
  Cancel in the pass panel shows `Esc`, and Escape cancels the cast like Cancel does.
- A planeswalker: its loyalty badge, and a click lists its loyalty abilities. No row of the list looks hovered until the pointer or the keyboard is on it.
- A battle: its defense badge and the opponent that protects it. A Siege asks for its protector when there are two opponents.
- Attackers picking a planeswalker or a battle to attack.
- A Saga and its lore badge. Read ahead asks which chapter it starts on, and the pass panel says `chooses the chapter to start on`.
  Only the chosen chapter triggers: starting on III gains 100 life, not 111 (rule 702.155a).
- A Vehicle that glows when it can be crewed, the crew picks on the table, and the crewed Vehicle in the creature lane.
- A Class and its level badge. A click asks for the cost of the next level.
- A leveler and its level, a Case and its solved badge, a Spacecraft and its charge counters.
- An Attraction and its lit numbers badge (`Lights ...`). At the beginning of its controller's precombat main phase, rolling to visit Attractions uses the die roll dialog when modifiers apply, shows the d6 roll in the random results overlay and log, and triggers only the Attractions whose lit numbers include the result.
- The legend rule: the player clicks the legendary permanent to keep.
- Gaining control: the permanent moves to the new controller's battlefield.
- A Room and its doors: see [rooms.md](rooms.md). A dungeon: see [dungeons.md](dungeons.md).
- Face-down, two-faced, melded and merged permanents: see [card-faces.md](card-faces.md).

## How to get to it (user POV)

1. Cast the permanent from the hand and pass with Space until it resolves.
2. Click it to use its abilities: equip, crew, level up, a loyalty ability.
3. Hover it to see its zoom. Right click to pin the zoom.

## Driving it with Playwright

- Journey: `apps/web/verify/permanents.spec.ts`.
- Tiles: `tile(page, 'viewer' | 'other', name)`. A pile has `data-qty`. Badges: `.badge-loyalty`, `.badge-defense`, `.badge-protector`, `.badge-lore`, `.badge-class`, `.badge-picked`, `.badge-lights`. Attachments: `.bf-attach`.
- Tokens for a pile: `makeTokens(page, name, seat, qty)` in the Sandbox view.
- Cards: Synthetic Squire (creature), Rampart (Aura), Blade (Equipment), Skiff (Vehicle), Chronicle (Saga), Sage (planeswalker), Bastion (Siege), Pennant (Class), Trainee (leveler), Casebook (Case), Gunboat (Spacecraft), Midway / Carousel / Coaster / Chime (Attractions and die roll triggers).
- The planeswalker and battle test plays at 3 seats, so the Siege asks for its protector, and the third seat attacks them.
- The tap and untap test taps a pile of Forests, passes to the end step of the other seat, and records the untap step with `clip` on the edge lane.
  `watchScrollBars` counts the painted frames in which a row of the seat shows a scroll bar, and the test expects none.
- The e2e checks: `e2e/phase4_permanents.spec.ts`, `e2e/phase4_abilities.spec.ts`, `e2e/m3_facedown.spec.ts` (levelers), `e2e/m4_class_meld.spec.ts`, `e2e/m5_designations.spec.ts`, `e2e/legend_rule.spec.ts`, `e2e/lane_layout.spec.ts`.

## Gotchas

- A creature is summoning sick on the turn it comes. To attack or crew with it, pass to the next turn of its controller (`passUntil` with `turnNumber >= 3`).
- A tile that glows is easy to mistake for a picked one. Move the pointer away before the screenshot.
- The zoom of a hover capture shows away from the tile: pass the whole table or seat as the part.
- A seat that holds more than seven cards discards in its cleanup step, which stops the turn before the untap step. Have the other seat play a card first.
- A row with a scroll bar has a client box shorter than its box (`offsetHeight > clientHeight`). `scrollWidth` is no test: a turning card makes it larger in a row that does not scroll too.
