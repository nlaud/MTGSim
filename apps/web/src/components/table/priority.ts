import { useCallback, useEffect, useRef, useState } from 'react';
import type { DecisionRequest } from '../../generated/DecisionRequest';
import type { GroupId } from '../../generated/GroupId';
import type { PriorityAction } from '../../generated/PriorityAction';

/**
 * True when the seat that holds priority can do something other than pass.
 * The engine decides this: it lists an action only when it is fully legal (timing,
 * costs and, once spells exist, legal targets), so an empty list means pass is the
 * only choice. New action kinds need no change here.
 */
export function priorityHasActions(request: DecisionRequest): boolean {
  return request.kind === 'priority' && request.actions.some((a) => a.kind !== 'activateAbility');
}

/** The actions of one kind from a list of priority actions. */
export function actionsOfKind<K extends PriorityAction['kind']>(
  actions: PriorityAction[],
  kind: K,
): Extract<PriorityAction, { kind: K }>[] {
  return actions.filter((action): action is Extract<PriorityAction, { kind: K }> => {
    return action.kind === kind;
  });
}

/** The hand groups that the priority request lets the player play as a land. */
export function playableLandIds(request: DecisionRequest | null): GroupId[] {
  if (request?.kind !== 'priority') {
    return [];
  }
  return actionsOfKind(request.actions, 'playLand').map((action) => action.groupId);
}

/** Full control per seat. A seat missing from the map has auto pass on. */
export type FullControlBySeat = Readonly<Record<number, boolean>>;

/**
 * True when the client passes this request for the player: the request is priority,
 * the player has no other action, and that player's full control is off.
 */
export function shouldAutoPass(
  request: DecisionRequest | null,
  fullControl: FullControlBySeat,
): boolean {
  if (request?.kind !== 'priority') {
    return false;
  }
  return fullControl[request.seat] !== true && !priorityHasActions(request);
}

/**
 * Full control for each seat. Pressing Control and Shift together, with no other key,
 * toggles it for the seat `controlSeat` names at that moment. A chord such as
 * Control+Shift+I does not toggle it.
 */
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

/**
 * The mana abilities that the request lets the player activate, one per source group.
 * A priority request lists them with its other actions, and a pay request lists them too.
 */
export function manaAbilityActions(
  request: DecisionRequest | null,
): Extract<PriorityAction, { kind: 'activateAbility' }>[] {
  const actions =
    request?.kind === 'priority'
      ? request.actions
      : request?.kind === 'payMana'
        ? request.manaAbilities
        : [];
  const seen = new Set<GroupId>();
  return actionsOfKind(actions, 'activateAbility').filter((a) => {
    if (seen.has(a.groupId)) return false;
    seen.add(a.groupId);
    return true;
  });
}
