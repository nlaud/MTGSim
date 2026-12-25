import { useState } from 'react';
import type { DecisionRequest } from '../../generated/DecisionRequest';
import type { Group } from '../../generated/Group';
import type { GroupId } from '../../generated/GroupId';
import type { GroupView } from '../../generated/GroupView';
import type { Qty } from '../../generated/Qty';

export interface TimeChange {
  add: number;
  remove: number;
}

export type TimeChanges = ReadonlyMap<GroupId, TimeChange>;

export type TimeTravelChoice = [GroupId, boolean];

export function nextTimeChange(change: TimeChange | undefined): TimeChange | undefined {
  if (!change) return { add: 1, remove: 0 };
  if (change.add > 0) return { add: 0, remove: 1 };
  return undefined;
}

export function withTimeChange(
  changes: TimeChanges,
  id: GroupId,
  change: TimeChange | undefined,
): Map<GroupId, TimeChange> {
  const next = new Map(changes);
  if (change && change.add + change.remove > 0) next.set(id, change);
  else next.delete(id);
  return next;
}

export function changedCopies(changes: TimeChanges): Map<GroupId, Qty> {
  return new Map([...changes].map(([id, { add, remove }]) => [id, (add + remove).toString()]));
}

export function timeTravelChoices(changes: TimeChanges): TimeTravelChoice[] {
  return [...changes].flatMap(([id, { add, remove }]) => [
    ...Array.from({ length: add }, (): TimeTravelChoice => [id, true]),
    ...Array.from({ length: remove }, (): TimeTravelChoice => [id, false]),
  ]);
}

export function timeChangeLabel(
  { add, remove }: TimeChange,
  copies: Qty,
): { text: string; title: string } {
  const single = copies === '1';
  const parts = [
    ...(add > 0 ? [single ? '+1 time' : `+1 x${add.toString()}`] : []),
    ...(remove > 0 ? [single ? '-1 time' : `-1 x${remove.toString()}`] : []),
  ];
  const titles = [
    ...(add > 0 ? [single ? 'Gets a time counter' : `${add.toString()} get a time counter`] : []),
    ...(remove > 0
      ? [single ? 'Loses a time counter' : `${remove.toString()} lose a time counter`]
      : []),
  ];
  return { text: parts.join(', '), title: titles.join(', ') };
}

interface PickState {
  index: number;
  changes: TimeChanges;
  boardDone: boolean;
  pile: GroupView | Group | null;
}

export function useTimeTravelPick(
  request: DecisionRequest | null | undefined,
  decisionIndex: number,
  send: (choices: TimeTravelChoice[]) => void,
) {
  const [state, setState] = useState<PickState>({
    index: -1,
    changes: new Map(),
    boardDone: false,
    pile: null,
  });
  const current: PickState =
    state.index === decisionIndex
      ? state
      : { index: decisionIndex, changes: new Map(), boardDone: false, pile: null };
  const options = request?.kind === 'chooseTimeTravel' ? request.options : [];
  const onBoard = options.some(([, inExile]) => !inExile);
  const exiled = options.flatMap(([id, inExile]) => (inExile ? [id] : []));

  return {
    changes: current.changes,
    pile: current.pile,
    pickingOnBoard: onBoard && !current.boardDone,
    exiled: onBoard && !current.boardDone ? [] : exiled,
    click: (group: GroupView | Group) => {
      setState(
        group.qty === '1'
          ? {
              ...current,
              changes: withTimeChange(
                current.changes,
                group.id,
                nextTimeChange(current.changes.get(group.id)),
              ),
            }
          : { ...current, pile: group },
      );
    },
    setPile: (change: TimeChange) => {
      if (!current.pile) return;
      setState({
        ...current,
        changes: withTimeChange(current.changes, current.pile.id, change),
        pile: null,
      });
    },
    closePile: () => {
      setState({ ...current, pile: null });
    },
    confirmBoard: () => {
      if (exiled.length > 0) setState({ ...current, boardDone: true });
      else send(timeTravelChoices(current.changes));
    },
    confirmExiled: (choices: TimeTravelChoice[]) => {
      send([...timeTravelChoices(current.changes), ...choices]);
    },
  };
}
