import type { CardType } from '../../generated/CardType';
import type { FullView } from '../../generated/FullView';
import type { Group } from '../../generated/Group';
import type { GroupView } from '../../generated/GroupView';

/**
 * What a permanent is comes from the types it has in play now (layer 4, rule 613.1d), never
 * from the types printed on its card: a crewed Vehicle is a creature, an animated land is a
 * creature and still a land, and a God that falls short of its condition is not a creature.
 */

/** The card types of a permanent in play now, or null when the view did not send them. */
export function typesInPlay(group: GroupView | Group): CardType[] | null {
  const state = group.state;
  if ('cardTypes' in state && 'typesInPlay' in state && state.typesInPlay) return state.cardTypes;
  return null;
}

/**
 * Whether a permanent has a card type now. When the view did not send the types in play, the
 * printed types decide (for a hand card or a token the game has not computed).
 */
export function hasTypeNow(group: GroupView | Group, type: CardType, printed: CardType[]): boolean {
  return (typesInPlay(group) ?? printed).includes(type);
}

/** Whether a permanent is a creature now. */
export function isCreatureNow(group: GroupView | Group, printed: CardType[] = []): boolean {
  return hasTypeNow(group, 'creature', printed);
}

/**
 * The Sandbox view lists permanents the way the game stores them, with the types it sends
 * beside them. This puts those types on each permanent so that the table asks the same
 * question of a Sandbox permanent as of one in a seat view.
 */
export function withTypesInPlay(view: FullView): FullView {
  const byGroup = new Map(view.battlefieldCardTypes.map((t) => [t.groupId, t.cardTypes]));
  return {
    ...view,
    battlefield: view.battlefield.map((group) => {
      const types = byGroup.get(group.id);
      if (types === undefined) return group;
      return { ...group, state: { ...group.state, cardTypes: types, typesInPlay: true } };
    }),
  };
}
