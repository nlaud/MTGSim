import type { CardType } from '../../generated/CardType';
import type { FullView } from '../../generated/FullView';
import type { Group } from '../../generated/Group';
import type { GroupView } from '../../generated/GroupView';

export function typesInPlay(group: GroupView | Group): CardType[] | null {
  const state = group.state;
  if ('cardTypes' in state && 'typesInPlay' in state && state.typesInPlay) return state.cardTypes;
  return null;
}

export function hasTypeNow(group: GroupView | Group, type: CardType, printed: CardType[]): boolean {
  return (typesInPlay(group) ?? printed).includes(type);
}

export function isCreatureNow(group: GroupView | Group, printed: CardType[] = []): boolean {
  return hasTypeNow(group, 'creature', printed);
}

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
        endAuraEffectCost: inPlay.endAuraEffectCost,
        currentName: inPlay.currentName,
        chosenText: inPlay.chosenText,
        chosenColors: inPlay.chosenColors,
        notedCardName: inPlay.notedCardName,
        typesInPlay: true,
      };
      return { ...group, state };
    }),
  };
}
