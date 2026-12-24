import type { Cost } from '../../generated/Cost';
import type { Gift } from '../../generated/Gift';
import type { Value } from '../../generated/Value';
import { formatQty } from '../cardStackUtils';
import { formatManaCost } from './manaCost';
import { describeFilter, withArticle } from './targetPrompt';

const fixedAmount = (value: Value): string | null =>
  typeof value === 'object' && 'fixed' in value ? formatQty(value.fixed) : null;

const several = (value: Value, noun: string) => {
  const amount = fixedAmount(value);
  return amount === '1' ? withArticle(noun) : `${amount ?? 'some'} ${noun}s`;
};

function describePayment(cost: Cost): string | null {
  if (typeof cost !== 'object') return null;
  if ('mana' in cost) return formatManaCost(cost.mana);
  if ('genericMana' in cost) return `{${fixedAmount(cost.genericMana) ?? 'X'}}`;
  if ('payLife' in cost) {
    const amount = fixedAmount(cost.payLife);
    return amount === null ? 'life' : `${amount} life`;
  }
  if ('payPlayerCounters' in cost) {
    const { kind, count } = cost.payPlayerCounters;
    return several(count, `${kind} counter`);
  }
  return null;
}

export function describeCost(cost: Cost[]): string {
  return cost
    .map(describePayment)
    .filter((text) => text !== null)
    .join(' and ');
}

const GIFTS: Record<Gift, string> = {
  card: 'a card',
  tappedFish: 'a tapped Fish',
  extraTurn: 'an extra turn',
  food: 'a Food',
  treasure: 'a Treasure',
  octopus: 'an Octopus',
};

export const describeGift = (gift: Gift): string => GIFTS[gift];

function describeDeed(cost: Cost): string | null {
  if (cost === 'forage') return 'forage';
  if (typeof cost !== 'object') return null;
  if ('collectEvidence' in cost) return `collect evidence ${cost.collectEvidence.toString()}`;
  if ('exileOthersFromGraveyard' in cost) {
    return `exile ${cost.exileOthersFromGraveyard.toString()} other cards from your graveyard`;
  }
  if ('blight' in cost) return `blight ${cost.blight.toString()}`;
  if ('waterbend' in cost) return `waterbend ${formatManaCost(cost.waterbend)}`;
  if ('sacrifice' in cost) {
    return `sacrifice ${several(cost.sacrifice.count, describeFilter(cost.sacrifice.filter))}`;
  }
  if ('tapUntapped' in cost) {
    const { filter, count } = cost.tapUntapped;
    const amount = fixedAmount(count);
    return amount === '1'
      ? `tap an untapped ${describeFilter(filter)} you control`
      : `tap ${amount ?? 'some'} untapped ${describeFilter(filter)}s you control`;
  }
  if ('returnToHand' in cost) {
    const { filter, count } = cost.returnToHand;
    const what = `${describeFilter(filter)} you control`;
    const amount = fixedAmount(count);
    return amount === '1'
      ? `return ${withArticle(what)} to its owner's hand`
      : `return ${amount ?? 'some'} ${describeFilter(filter)}s you control to their owner's hand`;
  }
  if ('handCard' in cost) {
    const { filter, action } = cost.handCard;
    const what = withArticle(`${describeFilter(filter)} card`);
    switch (action) {
      case 'reveal':
        return `reveal ${what} in your hand`;
      case 'exile':
        return `exile ${what} from your hand`;
      case 'discard':
        return `discard ${what}`;
    }
  }
  if ('teamwork' in cost) {
    return `tap creatures you control with total power ${cost.teamwork.toString()} or more`;
  }
  if ('promiseGift' in cost) return `promise an opponent ${describeGift(cost.promiseGift)}`;
  if ('craft' in cost) {
    const { materials, min, max } = cost.craft;
    const isAnything = typeof materials === 'object' && 'and' in materials && !materials.and.length;
    const what = isAnything ? 'permanents or cards' : describeFilter(materials);
    const count = max === min ? min.toString() : `${min.toString()} or more`;
    return `exile it, exile ${count} ${what} you control or from your graveyard`;
  }
  if ('champion' in cost) {
    const { filter } = cost.champion;
    const parts = typeof filter === 'object' && 'and' in filter ? filter.and : [filter];
    const quality = parts.filter((p) => !(typeof p === 'object' && 'not' in p));
    return `exile another ${describeFilter({ and: quality })} you control`;
  }
  if ('discardCard' in cost) return `discard ${several(cost.discardCard, 'card')}`;
  return null;
}

export const isMoreThanMana = (costs: Cost[]): boolean =>
  costs.some((cost) => typeof cost !== 'object' || !('mana' in cost));

export function turnUpCost(costs: Cost[]): string {
  const action = costAction(costs);
  return costs.some((cost) => describeDeed(cost) !== null)
    ? `: ${action.charAt(0).toLowerCase()}${action.slice(1)}`
    : ` ${describeCost(costs)}`;
}

export function costAction(cost: Cost[]): string {
  const paid = describeCost(cost);
  const steps = [
    ...(paid === '' ? [] : [`pay ${paid}`]),
    ...cost.map(describeDeed).filter((text) => text !== null),
  ];
  const text = steps.length === 0 ? 'pay the cost' : steps.join(' and ');
  return text.charAt(0).toUpperCase() + text.slice(1);
}
