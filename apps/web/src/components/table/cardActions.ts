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
import { abilityKindLabel, formatCardText, formatCosts, summarizeEffects } from './abilitySummary';
import { classLevelBars } from './classLevel';
import { formatManaCost } from './manaCost';

/** What choosing an entry of the menu of a card does. */
export type CardActionRun =
  | { kind: 'ability'; abilityIndex: number }
  | { kind: 'special'; action: SpecialActionKind }
  | { kind: 'cast' }
  | { kind: 'play' }
  | { kind: 'companion' };

/** One thing a click on a card can do. */
export interface CardAction {
  key: string;
  run: CardActionRun;
  kindLabel: string;
  costText: string;
  effectText: string;
  isLegal: boolean;
  disabledReason: string | null;
}

/** What the actions of a permanent depend on besides the permanent. */
export interface CardActionContext {
  cardName: string;
  legalActions: readonly PriorityAction[];
  isPriority: boolean;
  /** The seat that would act. */
  prioritySeat?: number | null | undefined;
  isOwnTurn?: boolean | undefined;
  isStackEmpty?: boolean | undefined;
  /** The rules text of each ability, from the view. */
  abilityTexts?: readonly AbilityText[] | undefined;
  /** Why the engine does not let the seat activate an ability now, for each such ability. */
  blockedAbilities?: readonly BlockedAbility[] | undefined;
}

/** The words for why an ability cannot be activated, from the reason the engine gives. */
function abilityBlockText(reason: AbilityBlock, label: string, sorcerySpeed: boolean): string {
  switch (reason) {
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
    case 'notEnoughCrewPower':
      return 'Not enough untapped creature power to crew';
    case 'cannotPayCost':
      return 'Cannot pay cost';
    case 'noLegalTargets':
      return label === 'Equip' ? 'No creature to attach it to' : 'No legal targets';
  }
}

/**
 * The cost and the effect of an activated ability in the words of its card: the text before and
 * after the first colon. An ability whose text has no colon, such as a keyword, is all effect,
 * and reminder text in parentheses is left out.
 */
export function splitAbilityText(text: string): { cost: string | null; effect: string } {
  const plain = text.replace(/\s*\([^()]*\)/g, '').trim();
  const colon = plain.indexOf(': ');
  if (colon < 0) return { cost: null, effect: plain };
  return { cost: plain.slice(0, colon), effect: plain.slice(colon + 2) };
}

/** The words for an activated ability: its rules text, or a summary when the text is unknown. */
export function activatedAbilityWords(
  groupId: GroupId,
  abilityIndex: number,
  ability: Extract<Ability, { activated: unknown }> | null,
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
  const isLoyalty = ability !== null && abilityKindLabel(ability) === 'Loyalty';
  return { cost: isLoyalty ? costs : (split.cost ?? costs), effect: split.effect };
}

/**
 * Everything a click on a permanent can do for the seat that acts, whether it can do it now or
 * not: turn it face up, unlock its doors, activate its abilities and take its special actions
 * (rules 116.2 and 602). A permanent that another player controls lists only what the seat can
 * do with it.
 */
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

  if (state.faceDown && 'turnUpCost' in state) {
    addSpecial(
      { kind: 'turnFaceUp' },
      { label: 'Special', cost: formatManaCost(state.turnUpCost), effect: 'Turn it face up.' },
    );
  }
  if ('doors' in state) {
    state.doors.forEach((door, index) => {
      if (door.unlocked) return;
      addSpecial(
        { kind: 'unlockDoor', door: index },
        {
          label: 'Special',
          cost: door.cost ? formatManaCost(door.cost) : '{0}',
          effect: `Unlock ${door.name}.`,
        },
        sorceryTime ? 'Cannot pay cost' : 'Sorcery speed only',
      );
    });
  }

  // Only the next level of a Class can be gained, so the other level bars are not shown.
  const nextLevel = 'classLevel' in state ? state.classLevel + 1 : null;
  const levelBars = classLevelBars(abilities);
  const otherBars = new Set(
    levelBars.filter((bar) => bar.level !== nextLevel).map((bar) => bar.abilityIndex),
  );

  // Paying to ignore the ability before this one until end of turn (rule 116.2d).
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
    const label = abilityKindLabel(ability);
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
      if (label === 'Crew') return 'Not enough untapped creature power to crew';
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

  // Paying to end the effect that made it an Aura (rule 116.2c).
  if ('endEffectCost' in state) {
    addSpecial(
      { kind: 'endEffect' },
      {
        label: 'Special',
        cost: formatManaCost(state.endEffectCost),
        effect: `End the effect that made ${cardName} an Aura.`,
      },
    );
  }
  return isMine ? actions : actions.filter((a) => a.isLegal || a.run.kind === 'special');
}

/**
 * The action a click takes at once, without asking: the only thing the permanent can do. While a
 * cost is paid only the abilities that can help count, since the others cannot be used then. A
 * pile always asks, for how many of it act.
 */
export function directAction(
  group: GroupView | Group,
  actions: readonly CardAction[],
  isPaying: boolean,
): CardAction | null {
  if (group.qty !== '1') return null;
  const choices = isPaying ? actions.filter((a) => a.isLegal) : actions;
  const only = choices.length === 1 ? choices[0] : undefined;
  return only?.isLegal ? only : null;
}
