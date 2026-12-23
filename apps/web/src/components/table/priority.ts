import { useCallback, useEffect, useRef, useState } from 'react';
import type { SpecialActionKind } from '../../generated/SpecialActionKind';
import type { DecisionRequest } from '../../generated/DecisionRequest';
import type { GroupId } from '../../generated/GroupId';
import type { PriorityAction } from '../../generated/PriorityAction';
import type { Step } from '../../generated/Step';

export function priorityHasActions(request: DecisionRequest): boolean {
  return (
    request.kind === 'priority' &&
    request.actions.some((a) => a.kind !== 'activateAbility' || !a.isManaAbility)
  );
}

export function actionsOfKind<K extends PriorityAction['kind']>(
  actions: PriorityAction[],
  kind: K,
): Extract<PriorityAction, { kind: K }>[] {
  return actions.filter((action): action is Extract<PriorityAction, { kind: K }> => {
    return action.kind === kind;
  });
}

export function activatableAbilityIds(request: DecisionRequest | null): GroupId[] {
  if (request?.kind === 'payMana') return request.convoke;
  if (request?.kind !== 'priority') {
    return [];
  }
  const ids = new Set<GroupId>();
  for (const action of actionsOfKind(request.actions, 'activateAbility')) {
    if (!action.isManaAbility) ids.add(action.groupId);
  }
  for (const { groupId, action } of specialActions(request)) {
    if (action.kind !== 'unlockDoor') ids.add(groupId);
  }
  return [...ids];
}

export function unlockableDoors(
  request: DecisionRequest | null,
): { groupId: GroupId; door: number }[] {
  return specialActions(request).flatMap(({ groupId, action }) =>
    action.kind === 'unlockDoor' ? [{ groupId, door: action.door }] : [],
  );
}

export function specialActions(
  request: DecisionRequest | null,
): { groupId: GroupId; action: SpecialActionKind }[] {
  if (request?.kind !== 'priority') {
    return [];
  }
  return actionsOfKind(request.actions, 'special').map((a) => ({
    groupId: a.groupId,
    action: a.action,
  }));
}

export function playableLandIds(request: DecisionRequest | null): GroupId[] {
  if (request?.kind !== 'priority') {
    return [];
  }
  return actionsOfKind(request.actions, 'playLand').map((action) => action.groupId);
}

export type FullControlBySeat = Readonly<Record<number, boolean>>;

export interface PriorityContext {
  step: Step;
  activePlayer: number;
  stack: readonly { state: { controller: number } }[];
  stackJustResolved: boolean;
  players?: readonly { controlledBy: number | null }[];
}

const OWN_TURN_STOPS: readonly Step[] = [
  'preCombatMain',
  'declareBlockers',
  'firstStrikeCombatDamage',
  'postCombatMain',
];
const OPPONENT_TURN_STOPS: readonly Step[] = [
  'declareAttackers',
  'declareBlockers',
  'firstStrikeCombatDamage',
  'endStep',
];

export function shouldAutoPass(
  request: DecisionRequest | null,
  fullControl: FullControlBySeat,
  context: PriorityContext,
): boolean {
  if (request?.kind !== 'priority') {
    return false;
  }
  const decider = context.players?.[request.seat]?.controlledBy ?? request.seat;
  if (fullControl[request.seat] === true || fullControl[decider] === true) {
    return false;
  }
  if (!priorityHasActions(request)) {
    return true;
  }
  const top = context.stack[0];
  if (top) {
    return top.state.controller === request.seat && !context.stackJustResolved;
  }
  const stops = request.seat === context.activePlayer ? OWN_TURN_STOPS : OPPONENT_TURN_STOPS;
  return !stops.includes(context.step);
}

export function useFullControl(
  controlSeat: number | null,
): [FullControlBySeat, (seat: number) => void] {
  const [fullControl, setFullControl] = useState<FullControlBySeat>({});
  const seatRef = useRef(controlSeat);
  useEffect(() => {
    seatRef.current = controlSeat;
  }, [controlSeat]);

  const toggle = useCallback((seat: number) => {
    setFullControl((current) => ({ ...current, [seat]: current[seat] !== true }));
  }, []);

  useEffect(() => {
    let armed = false;
    const onKeyDown = (e: KeyboardEvent) => {
      const isChord =
        (e.key === 'Control' && e.shiftKey && !e.altKey && !e.metaKey) ||
        (e.key === 'Shift' && e.ctrlKey && !e.altKey && !e.metaKey);
      armed = isChord;
    };
    const onKeyUp = (e: KeyboardEvent) => {
      const seat = seatRef.current;
      if (armed && seat !== null && (e.key === 'Control' || e.key === 'Shift')) {
        toggle(seat);
      }
      armed = false;
    };
    const disarm = () => {
      armed = false;
    };
    window.addEventListener('keydown', onKeyDown);
    window.addEventListener('keyup', onKeyUp);
    window.addEventListener('blur', disarm);
    return () => {
      window.removeEventListener('keydown', onKeyDown);
      window.removeEventListener('keyup', onKeyUp);
      window.removeEventListener('blur', disarm);
    };
  }, [toggle]);

  return [fullControl, toggle];
}

export function manaAbilityActions(
  request: DecisionRequest | null,
): Extract<PriorityAction, { kind: 'activateAbility' }>[] {
  const actions =
    request?.kind === 'priority'
      ? request.actions
      : request?.kind === 'payMana' || request?.kind === 'modifyDieRoll'
        ? request.manaAbilities
        : [];
  const seen = new Set<GroupId>();
  return actionsOfKind(actions, 'activateAbility').filter((a) => {
    if (!a.isManaAbility) return false;
    if (seen.has(a.groupId)) return false;
    seen.add(a.groupId);
    return true;
  });
}
