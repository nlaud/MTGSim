import type { Group } from '../../generated/Group';
import type { GroupView } from '../../generated/GroupView';
import type { KeywordId } from '../../generated/KeywordId';
import { formatQty } from '../cardStackUtils';
import { KEYWORD_NAMES } from './keywordNames';

export function castNotes(group: GroupView | Group): string[] {
  const s = group.state;
  const notes: string[] = [];
  if ('isCopy' in s && s.isCopy && s.kind?.kind === 'card') notes.push('Copy');
  if ('xValue' in s && s.xValue !== null) notes.push(`X = ${formatQty(s.xValue)}`);
  if ('chosenModes' in s && s.chosenModes.length > 0) {
    notes.push(
      `${s.chosenModes.length === 1 ? 'Mode' : 'Modes'} ${s.chosenModes.map((m) => (m + 1).toString()).join(', ')}`,
    );
  }
  if ('optionalCostsPaid' in s) {
    const kicked = s.optionalCostsPaid
      .filter(({ keyword }) => ['kicker', 'multikicker', 'stickerKicker'].includes(keyword))
      .reduce((sum, paid) => sum + paid.times, 0);
    if (kicked === 1) notes.push('Kicked');
    if (kicked > 1) notes.push(`Kicked ${kicked.toString()} times`);
    const paidFor = (keyword: KeywordId) =>
      s.optionalCostsPaid.some((paid) => paid.keyword === keyword);
    const replicated = s.optionalCostsPaid
      .filter((paid) => paid.keyword === 'replicate')
      .reduce((sum, paid) => sum + paid.times, 0);
    if (replicated > 0) {
      notes.push(`Replicated ${replicated === 1 ? 'once' : `${replicated.toString()} times`}`);
    }
    if (paidFor('buyback')) notes.push('Buyback');
    if (paidFor('entwine')) notes.push('Entwined');
    if (paidFor('offering')) notes.push('Offering');
    if (paidFor('bargain')) notes.push('Bargained');
    if (paidFor('casualty')) notes.push('Casualty');
    if (paidFor('teamwork')) notes.push('Teamwork');
    if (paidFor('offspring')) notes.push('Offspring');
    if (paidFor('gift')) {
      const recipient = 'chosenText' in s ? s.chosenText : undefined;
      notes.push(recipient ? `Gift for ${recipient}` : 'Gift promised');
    }
    const squads = s.optionalCostsPaid
      .filter((paid) => paid.keyword === 'squad')
      .reduce((sum, paid) => sum + paid.times, 0);
    if (squads > 0) notes.push(`Squad x${squads.toString()}`);
  }
  if ('spliced' in s) {
    notes.push(
      ...s.spliced.map((card) => `Spliced: ${typeof card === 'string' ? card : card.name}`),
    );
  }
  if ('isFused' in s && s.isFused) notes.push('Fused');
  if ('castFor' in s && s.castFor !== null) notes.push(KEYWORD_NAMES[s.castFor]);
  return notes;
}
