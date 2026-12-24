# Combinations of mechanics

States of the table that only two or more mechanics together can make.
Most of them were wrong before unit C of Wave 2, so the journeys here show the state that a player must see.

## Sub-features

- A commander in the second hand with every way to cast it: its normal cost, its dash cost, and face down for {3}.
- Combat damage to a player that a creature takes instead: the damage is on the creature, and the life total stays.
- An attacker that changes sides: it stands with its new controller and attacks no more.
- A pile of identical creatures where one sacrifices another, and where each one sees the sacrifice.
- A second Role of the same kind on one creature: only the new Role stays.
- A token copy of a planeswalker: it enters with its loyalty, and it stands beside the first one.
- A spell that resolves while an effect exiles every card on its way to a graveyard: it is in exile.
- A trigger of a land that enters and adds mana: it waits on the stack, and it asks for the color as it resolves.

## How to get to it (user POV)

1. Put the cards of the table below in a deck, and start a game with the Sandbox on.
2. Cast the spell, or click the creature on the table, and pick the target on the table.

| State                      | Cards                                           |
| -------------------------- | ----------------------------------------------- |
| Commander                  | Synthetic Veiled Regent as commander, and lands |
| Damage taken instead       | Synthetic Breakwater                            |
| Attacker changes sides     | Synthetic Enticement                            |
| Piles that sacrifice       | Synthetic Glutton, Synthetic Pallbearer         |
| Second Role                | Synthetic Dress Rehearsal, two times            |
| Copy of a planeswalker     | Synthetic Orator, Synthetic Mimeograph          |
| Exiled, not a graveyard    | Synthetic Purifier                              |
| Mana of a land that enters | Synthetic Rootcaller                            |

## Driving it with Playwright

- Journey: `apps/web/verify/combinations.spec.ts`.
- `startScene(page, deck, { hand, battlefield, creatures, otherHand, otherBattlefield })` sets up each state.
- The commander journey moves the opening hands of lands to the battlefield with `moveObjects`.

## Gotchas

- A cost that sacrifices one creature of a pile splits the pile while the ability is on the stack.
- Click the last tile of a name to pick a member of a pile that is not the source.
