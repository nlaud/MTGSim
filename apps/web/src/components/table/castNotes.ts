import type { Group } from '../../generated/Group';
import type { GroupView } from '../../generated/GroupView';
import { formatQty } from '../cardStackUtils';

export function castNotes(group: GroupView | Group): string[] {
  const s = group.state;
  const notes: string[] = [];
  if ('xValue' in s && s.xValue !== null) notes.push(`X = ${formatQty(s.xValue)}`);
  if ('chosenModes' in s && s.chosenModes.length > 0) {
    notes.push(
      `${s.chosenModes.length === 1 ? 'Mode' : 'Modes'} ${s.chosenModes.map((m) => (m + 1).toString()).join(', ')}`,
    );
  }
  if ('kickerPaid' in s && s.kickerPaid) notes.push('Kicked');
  if ('castWithFlashback' in s && s.castWithFlashback) notes.push('Flashback');
  return notes;
}
