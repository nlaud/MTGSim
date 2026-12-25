import type { CardDetail } from '../../generated/CardDetail';
import type { DecisionRequest } from '../../generated/DecisionRequest';
import type { Group } from '../../generated/Group';
import type { GroupId } from '../../generated/GroupId';
import type { GroupView } from '../../generated/GroupView';
import type { TargetChoice } from '../../generated/TargetChoice';
import type { DivisionControl } from './DivisionStepper';
import { getGroupCardInfo } from './types';

export function divisionPickOf(
  request: DecisionRequest | null | undefined,
): { total: number; targets: TargetChoice[] } | null {
  return request?.kind === 'chooseDivision'
    ? { total: request.total, targets: request.targets }
    : null;
}

export function evenDivision(total: number, count: number): number[] | null {
  if (count <= 0 || total < count) return null;
  const base = Math.floor(total / count);
  const extra = total % count;
  return Array.from({ length: count }, (_, i) => base + (i < extra ? 1 : 0));
}

export function adjustPart(parts: readonly number[], index: number, delta: number): number[] {
  return parts.map((part, i) => (i === index ? Math.max(1, part + delta) : part));
}

export function remaining(total: number, parts: readonly number[]): number {
  return total - parts.reduce((sum, part) => sum + part, 0);
}

export function isValidDivision(total: number, parts: readonly number[]): boolean {
  return parts.length > 0 && parts.every((p) => p >= 1) && remaining(total, parts) === 0;
}

export function divisionStatus(total: number, parts: readonly number[]): string {
  const left = remaining(total, parts);
  return left === 0
    ? `Divide ${total.toString()}: all divided`
    : `Divide ${total.toString()}: ${Math.abs(left).toString()} ${left > 0 ? 'left to give' : 'too many'}`;
}

export interface BuiltDivision {
  parts: number[];
  byGroup: ReadonlyMap<GroupId, DivisionControl>;
  bySeat: ReadonlyMap<number, DivisionControl>;
  extras: DivisionControl[];
  status: string;
  ready: boolean;
}

export function buildDivisionControls(params: {
  total: number;
  targets: readonly TargetChoice[];
  parts: readonly number[];
  playerNames: readonly string[];
  battlefield: readonly (GroupView | Group)[];
  stack: readonly (GroupView | Group)[];
  viewerHand: readonly (GroupView | Group)[] | null;
  graveyards: readonly (readonly (GroupView | Group)[])[];
  cardCache: Record<string, CardDetail>;
  tokenArt: Record<string, string | null>;
  onChange: (nextParts: number[]) => void;
}): BuiltDivision {
  const {
    total,
    targets,
    parts,
    playerNames,
    battlefield,
    stack,
    viewerHand,
    graveyards,
    cardCache,
    tokenArt,
    onChange,
  } = params;
  const activeParts = [...parts];
  const left = remaining(total, activeParts);
  const byGroup = new Map<GroupId, DivisionControl>();
  const bySeat = new Map<number, DivisionControl>();
  const extras: DivisionControl[] = [];

  const nameOfGroup = (id: GroupId): string | undefined => {
    const found =
      battlefield.find((g) => g.id === id) ??
      stack.find((g) => g.id === id) ??
      viewerHand?.find((g) => g.id === id) ??
      graveyards.flatMap((gy) => gy).find((g) => g.id === id);
    return found ? getGroupCardInfo(found, cardCache, tokenArt).name : undefined;
  };

  targets.forEach((t, index) => {
    if (t.kind === 'skipped') return;
    const name =
      t.kind === 'player'
        ? (playerNames[t.value] ?? `Seat ${(t.value + 1).toString()}`)
        : (nameOfGroup(t.value) ?? 'Target');
    const amount = activeParts[index] ?? 1;
    const control: DivisionControl = {
      name,
      amount,
      canLess: amount > 1,
      canMore: left > 0,
      onLess: () => {
        onChange(adjustPart(activeParts, index, -1));
      },
      onMore: () => {
        onChange(adjustPart(activeParts, index, 1));
      },
    };
    if (t.kind === 'player') bySeat.set(t.value, control);
    else if (battlefield.some((g) => g.id === t.value)) byGroup.set(t.value, control);
    else extras.push(control);
  });

  return {
    parts: activeParts,
    byGroup,
    bySeat,
    extras,
    status: divisionStatus(total, activeParts),
    ready: isValidDivision(total, activeParts),
  };
}
