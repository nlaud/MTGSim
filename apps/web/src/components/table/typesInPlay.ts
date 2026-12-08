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
 * The Sandbox view lists permanents the way the game stores them, with the characteristics
 * they have in play sent beside them. This puts those characteristics on each permanent, so
 * that the table asks the same questions of a Sandbox permanent as of one in a seat view: a
 * copy shows the power and toughness it copied, and a crewed Vehicle sits with the creatures.
 */
export function withCharacteristicsInPlay(view: FullView): FullView {
  const byGroup = new Map(view.battlefieldCharacteristics.map((c) => [c.groupId, c]));
  return {
    ...view,
    battlefield: view.battlefield.map((group) => {
      const inPlay = byGroup.get(group.id);
      if (inPlay === undefined) return group;
      const state = {
        ...group.state,
        cardTypes: inPlay.cardTypes,
        supertypes: inPlay.supertypes,
        subtypes: inPlay.subtypes,
        colors: inPlay.colors,
        effectivePower: inPlay.effectivePower,
        effectiveToughness: inPlay.effectiveToughness,
        effectiveKeywords: inPlay.effectiveKeywords,
        abilities: inPlay.abilities,
        trace: inPlay.trace,
        endEffectCost: inPlay.endEffectCost,
        currentName: inPlay.currentName,
        chosenText: inPlay.chosenText,
        notedCardName: inPlay.notedCardName,
        typesInPlay: true,
      };
      return { ...group, state };
    }),
  };
}
