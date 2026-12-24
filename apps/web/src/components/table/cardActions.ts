import type { Ability } from '../../generated/Ability';
import type { AbilityBlock } from '../../generated/AbilityBlock';
import type { AbilityText } from '../../generated/AbilityText';
import type { BlockedAbility } from '../../generated/BlockedAbility';
import type { Group } from '../../generated/Group';
import type { GroupId } from '../../generated/GroupId';
import type { GroupView } from '../../generated/GroupView';
import type { PriorityAction } from '../../generated/PriorityAction';
import type { SpecialAction } from '../../generated/SpecialAction';
import type { SpecialActionKind } from '../../generated/SpecialActionKind';
import {
  activatedAbilityLabel,
  formatCardText,
  formatCosts,
  summarizeEffects,
  type ActivatedAbility,
} from './abilitySummary';
import { classLevelBars } from './classLevel';
import { costAction, describeCost } from './describeCost';
import { formatManaCost } from './manaCost';

export type CardActionRun =
  | { kind: 'ability'; abilityIndex: number }
  | { kind: 'special'; action: SpecialActionKind }
  | { kind: 'convoke' }
  | { kind: 'cast' }
  | { kind: 'play' }
  | { kind: 'companion' };

export interface CardAction {
  key: string;
  run: CardActionRun;
  kindLabel: string;
  costText: string;
  effectText: string;
  isLegal: boolean;
  disabledReason: string | null;
}

export const CONVOKE_ACTION: CardAction = {
  key: 'convoke',
  run: { kind: 'convoke' },
  kindLabel: 'Tap to pay',
  costText: '{T}',
  effectText: 'Pay for one mana of the spell.',
  isLegal: true,
  disabledReason: null,
};

export interface CardActionContext {
  cardName: string;
  legalActions: readonly PriorityAction[];
  isPriority: boolean;
  prioritySeat?: number | null | undefined;
  isOwnTurn?: boolean | undefined;
  isStackEmpty?: boolean | undefined;
  abilityTexts?: readonly AbilityText[] | undefined;
  blockedAbilities?: readonly BlockedAbility[] | undefined;
}

function abilityBlockText(reason: AbilityBlock, label: string, sorcerySpeed: boolean): string {
  switch (reason) {
    case 'splitSecond':
      return 'A spell with split second is on the stack';
    case 'prohibited':
      return 'An effect stops this ability';
    case 'wrongTiming':
      return sorcerySpeed || label === 'Loyalty' ? 'Sorcery speed only' : 'Not at this time';
    case 'oncePerTurn':
      return label === 'Loyalty' ? 'Only one loyalty ability per turn' : 'Only once each turn';
    case 'conditionNotMet':
      return 'Its condition is not met';
    case 'tapped':
      return 'Already tapped';
    case 'summoningSick':
      return 'Summoning sick';
    case 'notEnoughLoyalty':
      return 'Not enough loyalty';
    case 'notEnoughMana':
      return 'Not enough mana';
    case 'alreadyUsed':
      return 'Already activated: only once';
    case 'notEnoughCrewPower':
      return `Not enough untapped creature power to ${label.toLowerCase()}`;
    case 'cannotPayCost':
      return 'Cannot pay cost';
    case 'noLegalTargets':
      return label === 'Equip' || label === 'Reconfigure'
        ? 'No creature to attach it to'
        : 'No legal targets';
  }
}

export function splitAbilityText(text: string): { cost: string | null; effect: string } {
  const plain = text.replace(/\s*\([^()]*\)/g, '').trim();
  const colon = plain.indexOf(': ');
  if (colon < 0) return { cost: null, effect: plain };
  return { cost: plain.slice(0, colon), effect: plain.slice(colon + 2) };
}

export function activatedAbilityWords(
  groupId: GroupId,
  abilityIndex: number,
  ability: ActivatedAbility | null,
  cardName: string,
  texts: readonly AbilityText[] = [],
): { cost: string; effect: string } {
  const text = texts.find((t) => t.groupId === groupId && t.abilityIndex === abilityIndex)?.text;
  const costs = ability ? formatCardText(formatCosts(ability.activated.costs), cardName) : '';
  if (text === undefined || text === '') {
    const effect = ability ? summarizeEffects(ability.activated.effects) : 'Activate its ability';
    return { cost: costs, effect: formatCardText(effect, cardName) };
  }
  const split = splitAbilityText(formatCardText(text, cardName));
  const isLoyalty = ability !== null && activatedAbilityLabel(ability) === 'Loyalty';
  return { cost: isLoyalty ? costs : (split.cost ?? costs), effect: split.effect };
}

export function suspendAction(
  groupId: GroupId,
  action: Extract<SpecialActionKind, { kind: 'suspend' }>,
  cardName: string,
  texts: readonly AbilityText[] = [],
): CardAction {
  const text = texts
    .filter((t) => t.groupId === groupId && t.text.startsWith('Suspend '))
    .at(action.option)?.text;
  const suspend = formatCardText(text ?? 'Suspend', cardName).replace(/\s*\([^()]*\)/g, '');
  const count = /^Suspend (\d+)/.exec(suspend)?.[1] ?? 'X';
  return {
    key: `suspend-${action.option.toString()}`,
    run: { kind: 'special', action },
    kindLabel: 'Special',
    costText: suspend,
    effectText: `Exile ${cardName} with ${count} time ${count === '1' ? 'counter' : 'counters'} on it.`,
    isLegal: true,
    disabledReason: null,
  };
}

export function plotAction(
  groupId: GroupId,
  action: Extract<SpecialActionKind, { kind: 'plot' }>,
  cardName: string,
  texts: readonly AbilityText[] = [],
  grantedCost?: string,
): CardAction {
  const text =
    texts.filter((t) => t.groupId === groupId && t.text.startsWith('Plot ')).at(action.option)
      ?.text ?? (grantedCost ? `Plot ${grantedCost}` : null);
  return {
    key: `plot-${action.option.toString()}`,
    run: { kind: 'special', action },
    kindLabel: 'Special',
    costText: text ? formatCardText(text, cardName).replace(/\s*\([^()]*\)/g, '') : 'Plot',
    effectText: `Exile ${cardName}. Cast it for free on a later turn, in your main phase.`,
    isLegal: true,
    disabledReason: null,
  };
}

export function foretellAction(
  groupId: GroupId,
  action: SpecialActionKind,
  cardName: string,
  texts: readonly AbilityText[] = [],
): CardAction {
  const text = texts.find((t) => t.groupId === groupId && t.text.startsWith('Foretell '))?.text;
  const cost = text
    ? formatCardText(text, cardName)
        .replace(/\s*\([^()]*\)/g, '')
        .replace(/^Foretell /, '')
    : null;
  return {
    key: 'foretell',
    run: { kind: 'special', action },
    kindLabel: 'Special',
    costText: 'Foretell: {2}',
    effectText: `Exile ${cardName} face down. Cast it on a later turn for ${cost ?? 'its foretell cost'}.`,
    isLegal: true,
    disabledReason: null,
  };
}

export function permanentActions(
  group: GroupView | Group,
  {
    cardName,
    legalActions,
    isPriority,
    prioritySeat = null,
    isOwnTurn = true,
    isStackEmpty = true,
    abilityTexts,
    blockedAbilities = [],
  }: CardActionContext,
): CardAction[] {
  const state = group.state;
  const abilities: Ability[] = 'abilities' in state ? state.abilities : [];
  const keywords = 'effectiveKeywords' in state ? state.effectiveKeywords : [];
  const isMine = prioritySeat === null || state.controller === prioritySeat;
  const sorceryTime = isOwnTurn && isStackEmpty;
  const actions: CardAction[] = [];

  const addSpecial = (
    action: SpecialActionKind,
    words: { label: string; cost: string; effect: string },
    blocked = 'Cannot pay cost',
  ) => {
    const isLegal = legalActions.some(
      (a) =>
        a.kind === 'special' &&
        a.groupId === group.id &&
        JSON.stringify(a.action) === JSON.stringify(action),
    );
    actions.push({
      key: JSON.stringify(action),
      run: { kind: 'special', action },
      kindLabel: words.label,
      costText: words.cost,
      effectText: words.effect,
      isLegal,
      disabledReason: isLegal ? null : isPriority ? blocked : 'Not your priority',
    });
  };

  if (state.faceDown && 'turnUpCosts' in state) {
    state.turnUpCosts.forEach((costs, cost) => {
      addSpecial(
        { kind: 'turnFaceUp', cost },
        {
          label: 'Special',
          cost: describeCost(costs) || costAction(costs),
          effect: 'Turn it face up.',
        },
      );
    });
  }

  const nextLevel = 'classLevel' in state ? state.classLevel + 1 : null;
  const levelBars = classLevelBars(abilities);
  const otherBars = new Set(
    levelBars.filter((bar) => bar.level !== nextLevel).map((bar) => bar.abilityIndex),
  );

  const addIgnoreStatic = (action: SpecialAction, abilityIndex: number) => {
    if (typeof action !== 'object') return;
    const { cost, any_player } = action.ignorePreviousStatic;
    addSpecial(
      { kind: 'useAbility', abilityIndex },
      {
        label: 'Special',
        cost: formatCardText(formatCosts(cost), cardName),
        effect: `You ignore the static ability of ${cardName} until end of turn.`,
      },
      !any_player && !isMine
        ? 'Only its controller can do this'
        : 'Cannot pay cost, or already ignored',
    );
  };

  abilities.forEach((ability, abilityIndex) => {
    if ('specialAction' in ability) {
      addIgnoreStatic(ability.specialAction, abilityIndex);
      return;
    }
    if (!('activated' in ability) || otherBars.has(abilityIndex)) return;
    const { costs, restrictions } = ability.activated;
    const label = activatedAbilityLabel(ability);
    const isLegal = legalActions.some(
      (a) =>
        a.kind === 'activateAbility' && a.groupId === group.id && a.abilityIndex === abilityIndex,
    );
    const why = (): string => {
      if (!isPriority) return 'Not your priority';
      const blocked = blockedAbilities.find(
        (b) => b.groupId === group.id && b.abilityIndex === abilityIndex,
      );
      if (blocked) {
        return abilityBlockText(blocked.reason, label, restrictions.includes('sorcerySpeed'));
      }
      if (label === 'Loyalty') {
        const loyalty = Number(state.counters.loyalty ?? '0');
        const short = costs.some(
          (c) => typeof c === 'object' && 'loyalty' in c && loyalty < Number(-c.loyalty),
        );
        if (short) return 'Not enough loyalty';
        return sorceryTime ? 'Only one loyalty ability per turn' : 'Sorcery speed only';
      }
      if (label === 'Crew' || label === 'Saddle') {
        return `Not enough untapped creature power to ${label.toLowerCase()}`;
      }
      if (label === 'Station') return 'No other untapped creature to tap';
      if (costs.includes('tap') && state.tapped) return 'Already tapped';
      if (costs.includes('tap') && state.summoningSick && !keywords.includes('haste')) {
        return 'Summoning sick';
      }
      if (restrictions.includes('sorcerySpeed') && !sorceryTime) return 'Sorcery speed only';
      return 'Cannot pay cost';
    };
    const words = activatedAbilityWords(group.id, abilityIndex, ability, cardName, abilityTexts);
    const isLevelUp = levelBars.some((bar) => bar.abilityIndex === abilityIndex);
    actions.push({
      key: `ability-${abilityIndex.toString()}`,
      run: { kind: 'ability', abilityIndex },
      kindLabel: isLevelUp ? 'Level up' : label,
      costText: words.cost,
      effectText:
        isLevelUp && nextLevel !== null ? `Becomes level ${nextLevel.toString()}.` : words.effect,
      isLegal,
      disabledReason: isLegal ? null : why(),
    });
  });

  if ('endAuraEffectCost' in state) {
    addSpecial(
      { kind: 'endEffect' },
      {
        label: 'Special',
        cost: formatManaCost(state.endAuraEffectCost),
        effect: `End the effect that made ${cardName} an Aura.`,
      },
    );
  }
  return isMine ? actions : actions.filter((a) => a.isLegal || a.run.kind === 'special');
}

export function directAction(
  group: GroupView | Group,
  actions: readonly CardAction[],
  isPaying: boolean,
): CardAction | null {
  if (group.qty !== '1' && !isPaying) return null;
  const choices = isPaying ? actions.filter((a) => a.isLegal) : actions;
  const only = choices.length === 1 ? choices[0] : undefined;
  return only?.isLegal ? only : null;
}
